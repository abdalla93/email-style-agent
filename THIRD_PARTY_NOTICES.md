# Third-party notices

Email Style Agent is distributed under the MIT License in [LICENSE](LICENSE).
The portable Windows build also redistributes the bundled Python 3.13.17
runtime and Python packages listed below. This document summarizes their
licenses and points to the full license texts. Individual wheel license files
remain inside the bundled site-packages under
`pipeline/vendor/python/Lib/site-packages/<package>.dist-info/licenses/`.

## Redistributed runtime and Python packages

| Component | Version | License | Notes |
|---|---|---|---|
| CPython | 3.13.17 | PSF-2.0 | Embedded Windows runtime. Full license history is in `pipeline/vendor/python/LICENSE.txt`. |
| libpff-python | 20261030 | LGPL-3.0-or-later | Python bindings for libpff (Outlook PST Adapter). Source: https://github.com/libyal/libpff . Project packaging: https://pypi.org/project/libpff-python/ . License texts: [LICENSES/LGPL-3.0-or-later.txt](LICENSES/LGPL-3.0-or-later.txt) and the incorporated [LICENSES/GPL-3.0-or-later.txt](LICENSES/GPL-3.0-or-later.txt). |
| mail-parser-reply | 1.36 | MIT | Quoted-history stripping in the parse pipeline. |
| beautifulsoup4 | 4.15.0 | MIT | Visible HTML text rendering in the parse pipeline. |
| python-dateutil | 4.0.0 | Apache-2.0 | Fallback date parsing. |
| numpy | 2.3.4 | BSD-3-Clause | Numerical arrays and cosine similarity. |
| fastembed | 0.9.1 | Apache-2.0 | Local ONNX embedding runtime. Model weights are not included. |
| onnxruntime | 1.32.0 | MIT | ONNX inference backend used by fastembed. |

The portable bundle also contains transitive Python dependencies (for example
`anyio`, `certifi`, `charset-normalizer`, `click`, `colorama`, `filelock`,
`flatbuffers`, `fsspec`, `h11`, `hf-xet`, `httpcore`, `httpx`,
`huggingface_hub`, `idna`, `loguru`, `mmh3`, `packaging`, `pillow`, `protobuf`,
`py_rust_stemmers`, `PyYAML`, `requests`, `soupsieve`, `tokenizers`, `tqdm`,
`typing_extensions`, `tzdata`, `urllib3`, and `win32_setctime`); their license
texts are preserved with each installed distribution in site-packages, and the
installed versions are recorded in
`pipeline/vendor/python/Lib/site-packages/.vendor-manifest.json`.

## libpff-python notice

`libpff-python` is licensed under the GNU Lesser General Public License,
version 3 or (at your option) any later version (LGPL-3.0-or-later). The
complete LGPL-3.0 text is in
[LICENSES/LGPL-3.0-or-later.txt](LICENSES/LGPL-3.0-or-later.txt); because it
incorporates the GNU General Public License version 3 terms, the GPL-3.0 text
is also included at
[LICENSES/GPL-3.0-or-later.txt](LICENSES/GPL-3.0-or-later.txt). The
corresponding libpff-python / libpff source is available at
https://github.com/libyal/libpff (release 20261030). The upstream wheel copy
of the license texts is also preserved in
`pipeline/vendor/python/Lib/site-packages/libpff_python-20261030.dist-info/licenses/`.

This notice and the included license texts and source link are provided for
redistribution compliance; they are not a formal legal review.
