import { useEffect, useRef } from "react";
import type { InputHTMLAttributes } from "react";

export type MaskedSecretInputProps = Omit<
  InputHTMLAttributes<HTMLInputElement>,
  "type" | "value" | "defaultValue"
> & {
  value: string;
};

/**
 * Masked password input whose value lives only in the live input property.
 * Keeping the input uncontrolled and syncing the value through the ref avoids
 * React mirroring a secret into the serialized `value` DOM attribute.
 */
export default function MaskedSecretInput({
  value,
  ...rest
}: MaskedSecretInputProps) {
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    const input = ref.current;
    if (!input) {
      return;
    }
    if (input.value !== value) {
      input.value = value;
    }
    input.removeAttribute("value");
  }, [value]);
  return <input {...rest} ref={ref} type="password" />;
}
