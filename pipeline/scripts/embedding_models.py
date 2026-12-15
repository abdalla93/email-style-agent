"""Embedding model catalog, explicit download/verification, and local loaders.

The catalog lives in ``pipeline/embedding_models.json`` and is shared with the
Rust workflow seam, which shows model name, size, license, and SHA-256 before
the user approves any download. Downloading into a cache outside the repo is
an explicit, user-approved step: the index builder and retriever never
download, they only load already-verified files from the cache.

Primary: ``intfloat/multilingual-e5-small`` int8 ONNX (custom fastembed model,
113 MiB weights, MIT), using the required ``query: `` / ``passage: `` prefixes.
Fallback: built-in ``paraphrase-multilingual-MiniLM-L12-v2`` (220 MB,
Apache-2.0), no prefixes.

Usage:
    python scripts/embedding_models.py prepare --cache-dir <dir> [--progress]
"""

from __future__ import annotations

import hashlib
import json
import re
import sys
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any, Callable, Iterable

import numpy as np

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from safe_print import run_safely, safe_print  # noqa: E402

CATALOG_PATH = SCRIPTS_DIR.parent / "embedding_models.json"
KEYWORD_ONLY_MODEL_ID = "keyword-only"
KEYWORD_ONLY_MODEL_NAME = "Keyword-only BM25 index (no embeddings)"
FAKE_MODEL_ID = "fake-hash-v1"
FAKE_MODEL_NAME = "Deterministic fake hash embedder (tests only)"
FAKE_DIMENSIONS = 48
MODELS_SUBDIR = "models"
READY_MARKER = ".ready.json"
DOWNLOAD_CHUNK = 256 * 1024

ProgressCallback = Callable[[dict[str, Any]], None]


class ModelError(RuntimeError):
    pass


class ModelDownloadError(ModelError):
    pass


class ChecksumError(ModelError):
    pass


class ModelNotReadyError(ModelError):
    pass


def load_catalog(path: Path | None = None) -> dict[str, Any]:
    target = Path(path) if path is not None else CATALOG_PATH
    return json.loads(target.read_text(encoding="utf-8"))


def get_model_spec(key: str, catalog: dict[str, Any] | None = None) -> dict[str, Any]:
    data = catalog if catalog is not None else load_catalog()
    if key not in ("primary", "fallback"):
        raise ValueError("unknown model key")
    return data[key]


def get_model_spec_by_id(
    model_id: str, catalog: dict[str, Any] | None = None
) -> dict[str, Any] | None:
    data = catalog if catalog is not None else load_catalog()
    for key in ("primary", "fallback"):
        spec = data.get(key)
        if isinstance(spec, dict) and spec.get("id") == model_id:
            return spec
    return None


def model_dir(cache_dir: Path | str, spec: dict[str, Any]) -> Path:
    return Path(cache_dir) / MODELS_SUBDIR / str(spec["id"])


def _marker_path(cache_dir: Path | str, spec: dict[str, Any]) -> Path:
    return model_dir(cache_dir, spec) / READY_MARKER


def model_files_ready(spec: dict[str, Any], cache_dir: Path | str) -> bool:
    """True when the cached model files match sizes and the ready marker.

    Never downloads or creates anything.
    """
    root = model_dir(cache_dir, spec)
    marker_path = _marker_path(cache_dir, spec)
    if not root.is_dir() or not marker_path.is_file():
        return False
    try:
        marker = json.loads(marker_path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return False
    if marker.get("id") != spec["id"]:
        return False
    if marker.get("checksumSha256") != spec["checksumSha256"]:
        return False
    for entry in spec["files"]:
        path = root / entry["path"]
        try:
            if not path.is_file() or path.stat().st_size != int(entry["size"]):
                return False
        except OSError:
            return False
    return True


def _sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def verify_model_files(
    spec: dict[str, Any],
    cache_dir: Path | str,
    *,
    verify_hashes: bool = True,
) -> bool:
    """Verify cached files exist with expected sizes and (optionally) SHA-256."""
    root = model_dir(cache_dir, spec)
    for entry in spec["files"]:
        path = root / entry["path"]
        try:
            if not path.is_file() or path.stat().st_size != int(entry["size"]):
                return False
            if verify_hashes and _sha256_file(path) != entry["sha256"]:
                return False
        except OSError:
            return False
    if verify_hashes:
        marker_path = _marker_path(cache_dir, spec)
        try:
            marker = json.loads(marker_path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return False
        if (
            marker.get("id") != spec["id"]
            or marker.get("checksumSha256") != spec["checksumSha256"]
        ):
            return False
    return True


def _emit(progress: ProgressCallback | None, payload: dict[str, Any]) -> None:
    if progress is not None:
        event = {"status": "progress"}
        event.update(payload)
        progress(event)


def _file_url(spec: dict[str, Any], relative_path: str) -> str:
    quoted = urllib.parse.quote(relative_path, safe="/")
    return (
        f"https://huggingface.co/{spec['repo']}/resolve/{spec['revision']}/{quoted}"
    )


def _download_file(
    url: str,
    destination: Path,
    expected_size: int,
    expected_sha256: str,
    progress: ProgressCallback | None,
    *,
    model_id: str,
    relative_path: str,
) -> None:
    destination.parent.mkdir(parents=True, exist_ok=True)
    if destination.is_file():
        try:
            if (
                destination.stat().st_size == expected_size
                and _sha256_file(destination) == expected_sha256
            ):
                return
        except OSError:
            pass
    temp = destination.with_name(destination.name + ".part")
    digest = hashlib.sha256()
    written = 0
    last_percent = -1
    try:
        request = urllib.request.Request(
            url, headers={"User-Agent": "email-style-agent/0.1"}
        )
        with urllib.request.urlopen(request, timeout=60) as response, temp.open(
            "wb"
        ) as handle:
            while True:
                chunk = response.read(DOWNLOAD_CHUNK)
                if not chunk:
                    break
                handle.write(chunk)
                digest.update(chunk)
                written += len(chunk)
                if expected_size > 0:
                    percent = int(written * 100 / expected_size)
                    if percent >= last_percent + 5 or written >= expected_size:
                        last_percent = percent
                        _emit(
                            progress,
                            {
                                "stage": "downloading",
                                "model": model_id,
                                "file": relative_path,
                                "doneBytes": written,
                                "totalBytes": expected_size,
                            },
                        )
    except Exception as error:  # noqa: BLE001 - map all download failures to a safe error
        try:
            temp.unlink(missing_ok=True)
        except OSError:
            pass
        raise ModelDownloadError("model download failed") from error
    if written != expected_size or digest.hexdigest() != expected_sha256:
        try:
            temp.unlink(missing_ok=True)
        except OSError:
            pass
        raise ChecksumError("model file failed size/checksum verification")
    temp.replace(destination)


def download_model_files(
    spec: dict[str, Any],
    cache_dir: Path | str,
    progress: ProgressCallback | None = None,
) -> Path:
    """Download and verify every file for a catalog model into the cache."""
    root = model_dir(cache_dir, spec)
    files = spec["files"]
    total_files = len(files)
    for index, entry in enumerate(files, start=1):
        relative = entry["path"]
        destination = root / relative
        _emit(
            progress,
            {
                "stage": "downloading",
                "model": spec["id"],
                "file": relative,
                "fileIndex": index,
                "fileCount": total_files,
                "doneBytes": 0,
                "totalBytes": int(entry["size"]),
            },
        )
        _download_file(
            _file_url(spec, relative),
            destination,
            int(entry["size"]),
            entry["sha256"],
            progress,
            model_id=spec["id"],
            relative_path=relative,
        )
    marker = {
        "schema": 1,
        "id": spec["id"],
        "repo": spec["repo"],
        "revision": spec["revision"],
        "checksumSha256": spec["checksumSha256"],
        "files": [
            {"path": entry["path"], "size": entry["size"], "sha256": entry["sha256"]}
            for entry in files
        ],
    }
    root.mkdir(parents=True, exist_ok=True)
    _marker_path(cache_dir, spec).write_text(
        json.dumps(marker, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    if not verify_model_files(spec, cache_dir, verify_hashes=True):
        raise ChecksumError("cached model failed verification")
    return root


# ---------------------------------------------------------------------------
# Deterministic fake embedder (tests / fake-embedder mode)
# ---------------------------------------------------------------------------

_FAKE_TOKEN_RE = re.compile(r"[0-9a-z_]+|[\u0600-\u06ff]+")
_FAKE_PREFIX_RE = re.compile(r"^\s*(?:query|passage)\s*:\s*", re.IGNORECASE)


def _fake_embed_text(text: str, dimensions: int) -> np.ndarray:
    from hybrid_common import normalize_arabic_search

    normalized = normalize_arabic_search(_FAKE_PREFIX_RE.sub("", str(text or "")))
    vector = np.zeros(dimensions, dtype=np.float32)
    for token in _FAKE_TOKEN_RE.findall(normalized):
        digest = hashlib.sha256(token.encode("utf-8")).digest()
        index = int.from_bytes(digest[:4], "big") % dimensions
        sign = 1.0 if digest[4] & 1 else -1.0
        vector[index] += sign
    norm = float(np.linalg.norm(vector))
    if norm > 0:
        vector /= norm
    return vector.astype(np.float32)


class FakeEmbedder:
    """Deterministic, offline bag-of-tokens hash embedder for tests."""

    model_id = FAKE_MODEL_ID
    model_name = FAKE_MODEL_NAME
    dimensions = FAKE_DIMENSIONS
    keyword_only = False

    def __init__(self, dimensions: int = FAKE_DIMENSIONS):
        self.dimensions = int(dimensions)

    def embed_passages(self, texts: Iterable[str]) -> np.ndarray:
        items = list(texts)
        if not items:
            return np.zeros((0, self.dimensions), dtype=np.float32)
        rows = [_fake_embed_text(item, self.dimensions) for item in items]
        return np.asarray(rows, dtype=np.float32)

    def embed_query(self, text: str) -> np.ndarray:
        return _fake_embed_text(text, self.dimensions)


# ---------------------------------------------------------------------------
# Real embedder via fastembed + onnxruntime (local files only)
# ---------------------------------------------------------------------------


def _load_fastembed(spec: dict[str, Any], cache_dir: Path | str) -> Any:
    from fastembed import TextEmbedding
    from fastembed.common.model_description import ModelSource, PoolingType

    cache_path = str(Path(cache_dir).resolve())
    local_dir = str(model_dir(cache_dir, spec).resolve())
    model_name = spec["fastembedName"]
    if spec.get("key") == "primary":
        registered = {
            str(item.get("model", "")).lower()
            for item in TextEmbedding.list_supported_models()
        }
        if model_name.lower() not in registered:
            TextEmbedding.add_custom_model(
                model=model_name,
                pooling=PoolingType.MEAN,
                normalization=True,
                sources=ModelSource(hf=spec["repo"]),
                dim=int(spec["dimensions"]),
                model_file=spec["modelFile"],
                description=spec["displayName"],
                license=spec["license"],
                size_in_gb=float(spec["sizeBytes"]) / 1_000_000_000,
                additional_files=[],
            )
    return TextEmbedding(
        model_name=model_name,
        cache_dir=cache_path,
        specific_model_path=local_dir,
        local_files_only=True,
    )


def _normalize_rows(array: np.ndarray) -> np.ndarray:
    matrix = np.asarray(array, dtype=np.float32)
    if matrix.ndim == 1:
        matrix = matrix.reshape(1, -1)
    norms = np.linalg.norm(matrix, axis=1, keepdims=True)
    safe = np.where(norms > 0, norms, 1.0)
    normalized = matrix / safe
    return normalized.astype(np.float32, copy=False)


class RealEmbedder:
    """Local fastembed embedder loaded from already-downloaded cache files."""

    model_name: str
    keyword_only = False

    def __init__(self, spec: dict[str, Any], cache_dir: Path | str):
        if not model_files_ready(spec, cache_dir):
            raise ModelNotReadyError("model files are not ready in the cache")
        self.spec = spec
        self.model_id = str(spec["id"])
        self.model_name = str(spec["name"])
        self.dimensions = int(spec["dimensions"])
        self._passage_prefix = str(spec.get("passagePrefix") or "")
        self._query_prefix = str(spec.get("queryPrefix") or "")
        self._embedder = _load_fastembed(spec, cache_dir)

    def _embed(self, texts: list[str]) -> np.ndarray:
        if not texts:
            return np.zeros((0, self.dimensions), dtype=np.float32)
        result = np.asarray(
            list(self._embedder.embed(texts, batch_size=16)), dtype=np.float32
        )
        if result.ndim != 2 or result.shape[1] != self.dimensions:
            raise ModelError("embedding dimensions did not match the catalog")
        if not np.all(np.isfinite(result)):
            raise ModelError("embedding contained non-finite values")
        return _normalize_rows(result)

    def embed_passages(self, texts: Iterable[str]) -> np.ndarray:
        items = [self._passage_prefix + str(text) for text in texts]
        return self._embed(items)

    def embed_query(self, text: str) -> np.ndarray:
        matrix = self._embed([self._query_prefix + str(text)])
        return matrix[0]

    def count_parameters_hint(self) -> int:
        return self.dimensions


def _error_code(error: Exception) -> str:
    if isinstance(error, ChecksumError):
        return "checksum_mismatch"
    if isinstance(error, ModelDownloadError):
        return "download_failed"
    if isinstance(error, ModelNotReadyError):
        return "model_not_ready"
    return "model_load_failed"


def prepare_embedding_model(
    cache_dir: Path | str,
    progress: ProgressCallback | None = None,
    *,
    embedder_cls: type[RealEmbedder] = RealEmbedder,
    catalog: dict[str, Any] | None = None,
) -> dict[str, Any]:
    """Download, verify, and smoke-load the primary model; fall back to MiniLM.

    Never raises for model/download failures; returns a safe JSON-able result.
    """
    data = catalog if catalog is not None else load_catalog()
    cache_root = Path(cache_dir)
    first_error: str | None = None
    for key in ("primary", "fallback"):
        spec = data[key]
        try:
            _emit(
                progress,
                {"stage": "checking", "model": spec["id"], "key": key},
            )
            if not verify_model_files(spec, cache_root, verify_hashes=True):
                download_model_files(spec, cache_root, progress)
            if not verify_model_files(spec, cache_root, verify_hashes=True):
                raise ChecksumError("cached model failed verification")
            _emit(progress, {"stage": "loading", "model": spec["id"], "key": key})
            embedder = embedder_cls(spec, cache_root)
            probe = embedder.embed_query("synthetic embedding smoke probe")
            if probe.shape != (int(spec["dimensions"]),):
                raise ModelError("unexpected probe embedding shape")
            if not np.all(np.isfinite(probe)):
                raise ModelError("non-finite probe embedding")
            return {
                "status": "ok",
                "schema": 1,
                "selectedModelId": spec["id"],
                "selectedKey": key,
                "modelName": spec["name"],
                "displayName": spec["displayName"],
                "license": spec["license"],
                "checksumSha256": spec["checksumSha256"],
                "sizeBytes": spec["sizeBytes"],
                "downloadSizeBytes": spec["downloadSizeBytes"],
                "dimensions": int(spec["dimensions"]),
                "cacheDir": str(cache_root),
                "fallbackUsed": key != "primary",
                "primaryErrorCode": first_error if key == "fallback" else None,
            }
        except Exception as error:  # noqa: BLE001 - safe error code only
            if key == "primary":
                first_error = _error_code(error)
            else:
                return {
                    "status": "error",
                    "code": "model_prepare_failed",
                    "primaryErrorCode": first_error,
                    "fallbackErrorCode": _error_code(error),
                }
    return {"status": "error", "code": "model_prepare_failed"}


def parse_args(argv: list[str] | None) -> dict[str, Any]:
    args = list(sys.argv[1:] if argv is None else argv)
    options: dict[str, Any] = {
        "command": None,
        "cache_dir": None,
        "progress": False,
    }
    index = 0
    while index < len(args):
        token = args[index]
        if token in ("prepare",) and options["command"] is None:
            options["command"] = token
            index += 1
            continue
        if token == "--cache-dir" and index + 1 < len(args):
            options["cache_dir"] = args[index + 1]
            index += 2
            continue
        if token.startswith("--cache-dir="):
            options["cache_dir"] = token.split("=", 1)[1]
            index += 1
            continue
        if token == "--progress":
            options["progress"] = True
            index += 1
            continue
        raise ValueError("unknown argument")
    if options["command"] != "prepare":
        raise ValueError("prepare command required")
    if not options["cache_dir"]:
        raise ValueError("cache dir required")
    return options


def main(argv: list[str] | None) -> int:
    options = parse_args(argv)
    progress = None
    if options["progress"]:
        def progress(event: dict[str, Any]) -> None:
            safe_print(json.dumps(event, ensure_ascii=False, sort_keys=True))
    result = prepare_embedding_model(options["cache_dir"], progress)
    safe_print(json.dumps(result, ensure_ascii=False, sort_keys=True))
    return 0 if result.get("status") == "ok" else 1


if __name__ == "__main__":
    raise SystemExit(run_safely(main))
