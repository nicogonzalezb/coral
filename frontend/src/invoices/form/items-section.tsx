import { Plus } from "lucide-react";
import type { FieldErrors } from "./fields";
import { ItemRow } from "./item-row";
import type { DraftEditor } from "./use-draft";

export function ItemsSection({ editor, errors }: { editor: DraftEditor; errors: FieldErrors }) {
  const { items } = editor.draft;
  return (
    <section className="form-section">
      <div className="section-heading">
        <div>
          <div className="eyebrow">02 / PRODUCTOS Y SERVICIOS</div>
          <h2>Ítems de la factura</h2>
        </div>
        <span className="small muted">Precios sin IVA · COP</span>
      </div>
      <div className="items">
        {items.map((line, index) => (
          <ItemRow
            key={index}
            line={line}
            index={index}
            canRemove={items.length !== 1}
            errors={errors}
            onChange={(key, value) => editor.changeItem(index, key, value)}
            onRemove={() => editor.removeItem(index)}
          />
        ))}
      </div>
      <button type="button" className="btn btn-ghost" onClick={editor.addItem}>
        <Plus size={18} /> Agregar ítem
      </button>
    </section>
  );
}
