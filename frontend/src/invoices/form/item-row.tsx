import type { ChangeEvent } from "react";
import { Trash2 } from "lucide-react";
import type { Item } from "../../api";
import type { FieldErrors } from "./fields";
import { InputField, SelectField } from "./fields";

export function ItemRow({
  line,
  index,
  canRemove,
  errors,
  onChange,
  onRemove,
}: {
  line: Item;
  index: number;
  canRemove: boolean;
  errors: FieldErrors;
  onChange: (key: keyof Item, value: string) => void;
  onRemove: () => void;
}) {
  const fieldName = (key: keyof Item) => `items.${index}.${key}`;
  const numberInput = (key: keyof Item) => ({
    name: fieldName(key),
    required: true,
    type: "number",
    value: line[key],
    onChange: (e: ChangeEvent<HTMLInputElement>) => onChange(key, e.target.value),
    error: errors[fieldName(key)],
  });
  return (
    <div className="item-row">
      <InputField
        label="Descripción"
        className="description"
        name={fieldName("description")}
        required
        value={line.description}
        onChange={(e) => onChange("description", e.target.value)}
        error={errors[fieldName("description")]}
      />
      <InputField label="Cantidad" {...numberInput("quantity")} min="0.000001" step="any" />
      <InputField label="Precio unitario" {...numberInput("unit_price")} min="0" step="0.01" />
      <InputField label="Dcto. %" {...numberInput("discount_percent")} min="0" max="100" step="0.01" />
      <SelectField
        label="IVA %"
        name={fieldName("tax_percent")}
        value={line.tax_percent}
        onChange={(e) => onChange("tax_percent", e.target.value)}
        error={errors[fieldName("tax_percent")]}
      >
        <option value="19">19%</option>
        <option value="5">5%</option>
        <option value="0">0%</option>
      </SelectField>
      <button
        type="button"
        className="btn btn-icon btn-secondary"
        disabled={!canRemove}
        aria-label={`Quitar ítem ${index + 1}`}
        onClick={onRemove}
      >
        <Trash2 size={18} />
      </button>
    </div>
  );
}
