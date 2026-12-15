import type { InputHTMLAttributes, ReactNode, SelectHTMLAttributes } from "react";

export type FieldErrors = Record<string, string>;

export function FieldError({ message }: { message?: string }) {
  return message ? (
    <small className="field-error" role="alert">
      {message}
    </small>
  ) : null;
}

type InputFieldProps = InputHTMLAttributes<HTMLInputElement> & {
  label: string;
  error?: string;
  hint?: ReactNode;
};

export function InputField({ label, className, error, hint, ...input }: InputFieldProps) {
  return (
    <label className={className}>
      {label}
      <input {...input} />
      {hint}
      <FieldError message={error} />
    </label>
  );
}

type SelectFieldProps = SelectHTMLAttributes<HTMLSelectElement> & {
  label: string;
  error?: string;
};

export function SelectField({ label, error, children, ...select }: SelectFieldProps) {
  return (
    <label>
      {label}
      <select {...select}>{children}</select>
      <FieldError message={error} />
    </label>
  );
}
