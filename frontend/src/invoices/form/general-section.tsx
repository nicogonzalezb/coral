import type { Draft } from "../../api";
import type { FieldErrors } from "./fields";
import { InputField, SelectField } from "./fields";
import type { DraftEditor } from "./use-draft";

type SectionProps = { editor: DraftEditor; errors: FieldErrors };

export function GeneralSection({ editor, errors }: SectionProps) {
  return (
    <section className="form-section">
      <div className="section-heading">
        <div>
          <div className="eyebrow">01 / INFORMACIÓN GENERAL</div>
          <h1>
            Factura de venta<span className="red-dot">.</span>
          </h1>
        </div>
        <span className="small muted">
          COP · Consecutivo asignado al emitir
        </span>
      </div>
      <div className="fields-grid">
        <IdentityFields editor={editor} errors={errors} />
        <ContactFields editor={editor} errors={errors} />
        <PaymentFields editor={editor} errors={errors} />
      </div>
    </section>
  );
}

function IdentityFields({ editor, errors }: SectionProps) {
  const { draft, change, changeCustomer } = editor;
  return (
    <>
      <InputField
        label="Nombre o razón social del cliente"
        className="wide"
        name="customer.name"
        required
        maxLength={200}
        value={draft.customer.name}
        onChange={(e) => changeCustomer("name", e.target.value)}
        error={errors["customer.name"]}
      />
      <InputField
        label="Fecha de emisión"
        name="issue_date"
        type="date"
        required
        value={draft.issue_date}
        onChange={(e) => change("issue_date", e.target.value)}
        error={errors["issue_date"]}
      />
      <SelectField
        label="Tipo de documento"
        name="customer.document_type"
        value={draft.customer.document_type}
        onChange={(e) => changeCustomer("document_type", e.target.value)}
      >
        <option value="NIT">NIT</option>
        <option value="CC">Cédula de ciudadanía</option>
        <option value="CE">Cédula de extranjería</option>
        <option value="TI">Tarjeta de identidad</option>
        <option value="PASSPORT">Pasaporte</option>
      </SelectField>
      <SelectField
        label="Tipo de persona"
        name="customer.type_organization"
        value={draft.customer.type_organization || "company"}
        onChange={(e) => changeCustomer("type_organization", e.target.value)}
      >
        <option value="company">Persona jurídica</option>
        <option value="person">Persona natural</option>
      </SelectField>
      <DocumentNumberFields editor={editor} errors={errors} />
    </>
  );
}

function DocumentNumberFields({ editor, errors }: SectionProps) {
  const { draft, changeCustomer } = editor;
  return (
    <>
      <InputField
        label="Número de documento"
        name="customer.document_number"
        required
        inputMode="numeric"
        value={draft.customer.document_number}
        onChange={(e) => changeCustomer("document_number", e.target.value)}
        error={errors["customer.document_number"]}
      />
      {draft.customer.document_type === "NIT" && (
        <InputField
          label="Dígito de verificación"
          name="customer.dv"
          inputMode="numeric"
          pattern="[0-9]"
          maxLength={1}
          value={draft.customer.dv || ""}
          onChange={(e) => changeCustomer("dv", e.target.value)}
          error={errors["customer.dv"]}
        />
      )}
    </>
  );
}

function ContactFields({ editor, errors }: SectionProps) {
  const { draft, changeCustomer } = editor;
  return (
    <>
      <InputField
        label="Correo del cliente"
        name="customer.email"
        required
        type="email"
        value={draft.customer.email}
        onChange={(e) => changeCustomer("email", e.target.value)}
        error={errors["customer.email"]}
      />
      <InputField
        label="Dirección"
        className="wide"
        name="customer.address"
        required
        value={draft.customer.address}
        onChange={(e) => changeCustomer("address", e.target.value)}
        error={errors["customer.address"]}
      />
      <InputField
        label="Municipio · código Matias"
        name="customer.city"
        required
        inputMode="numeric"
        pattern="[0-9]+"
        value={draft.customer.city}
        onChange={(e) => changeCustomer("city", e.target.value)}
        hint={<small className="muted">Identificador del catálogo del proveedor.</small>}
        error={errors["customer.city"]}
      />
      <InputField
        label="Teléfono"
        name="customer.phone"
        required
        type="tel"
        value={draft.customer.phone}
        onChange={(e) => changeCustomer("phone", e.target.value)}
        error={errors["customer.phone"]}
      />
    </>
  );
}

function PaymentFields({ editor, errors }: SectionProps) {
  const { draft, change, changePaymentForm } = editor;
  return (
    <>
      <SelectField
        label="Forma de pago"
        name="payment_form"
        value={draft.payment_form}
        onChange={(e) => changePaymentForm(e.target.value as Draft["payment_form"])}
      >
        <option value="cash">Contado</option>
        <option value="credit">Crédito</option>
      </SelectField>
      <SelectField
        label="Medio de pago"
        name="payment_method"
        value={draft.payment_method}
        onChange={(e) => change("payment_method", e.target.value as Draft["payment_method"])}
      >
        <option value="bank_transfer">Transferencia bancaria</option>
        <option value="cash">Efectivo</option>
        <option value="card">Tarjeta</option>
        <option value="other">Otro</option>
      </SelectField>
      {draft.payment_form === "credit" && (
        <InputField
          label="Fecha de vencimiento"
          name="due_date"
          required
          type="date"
          min={draft.issue_date}
          value={draft.due_date || ""}
          onChange={(e) => change("due_date", e.target.value)}
          error={errors["due_date"]}
        />
      )}
    </>
  );
}
