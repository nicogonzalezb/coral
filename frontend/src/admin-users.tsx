import React, { useCallback, useEffect, useState } from "react";
import { Plus } from "lucide-react";
import { ApiError } from "./api";
import { addMember, changeMember, listMembers } from "./admin-api";
import type { Member, Role } from "./admin-api";
import { ErrorBox } from "./ui";

const roleNames: Record<Role, string> = {
  admin: "Administrador",
  facturador: "Facturador",
};
const emptyMember = { user_id: "", role: "facturador" as Role, name: "", email: "" };
const memberLabel = (member: Member) => member.name || member.email || member.user_id;

export function UsersScreen({
  companyId,
  currentUserId,
  onOwnAccessChanged,
}: {
  companyId: string;
  currentUserId: string;
  onOwnAccessChanged: () => void;
}) {
  const [members, setMembers] = useState<Member[] | null>(null);
  const [draft, setDraft] = useState(emptyMember);
  const [fields, setFields] = useState<Record<string, string>>({});
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const load = useCallback(async () => {
    setError("");
    try {
      setMembers((await listMembers(companyId)).items);
    } catch (e) {
      setError((e as Error).message);
    }
  }, [companyId]);
  useEffect(() => {
    void load();
  }, [load]);
  async function run(action: () => Promise<void>) {
    setBusy(true);
    setError("");
    setFields({});
    try {
      await action();
    } catch (e) {
      setError((e as Error).message);
      if (e instanceof ApiError) setFields(e.fields);
    } finally {
      setBusy(false);
    }
  }
  function change(member: Member, update: { role?: Role; active?: boolean }, question: string) {
    if (!window.confirm(question)) return;
    void run(async () => {
      const result = await changeMember(companyId, member.user_id, update);
      if (member.user_id === currentUserId) {
        onOwnAccessChanged();
        if (result.role !== "admin" || !result.active) return;
      }
      await load();
    });
  }
  function submit(event: React.FormEvent) {
    event.preventDefault();
    void run(async () => {
      await addMember(companyId, {
        user_id: draft.user_id.trim(),
        role: draft.role,
        name: draft.name.trim() || null,
        email: draft.email.trim() || null,
      });
      setDraft(emptyMember);
      await load();
    });
  }
  const fieldError = (name: string) =>
    fields[name] && (
      <small className="field-error" role="alert">
        {fields[name]}
      </small>
    );
  return (
    <>
      <div className="page-heading">
        <div>
          <div className="eyebrow">CONFIGURACIÓN</div>
          <h1>
            Usuarios<span className="red-dot">.</span>
          </h1>
          <p className="muted">
            El administrador configura la empresa. El facturador solo factura.
          </p>
        </div>
      </div>
      <ErrorBox message={error} />
      {!members ? (
        error ? (
          <button className="btn btn-secondary" onClick={() => void load()}>
            Reintentar
          </button>
        ) : (
          <div role="status" className="empty">
            Cargando usuarios…
          </div>
        )
      ) : (
        <ul className="member-list">
          {members.map((member) => (
            <li key={member.user_id}>
              <div>
                <strong>{memberLabel(member)}</strong>
                <small>{member.user_id}</small>
              </div>
              <label>
                <span className="sr-only">Rol de {memberLabel(member)}</span>
                <select
                  value={member.role}
                  disabled={busy || !member.active}
                  onChange={(e) =>
                    change(
                      member,
                      { role: e.target.value as Role },
                      `¿Cambiar el rol de ${memberLabel(member)} a ${roleNames[e.target.value as Role]}?`,
                    )
                  }
                >
                  <option value="admin">{roleNames.admin}</option>
                  <option value="facturador">{roleNames.facturador}</option>
                </select>
              </label>
              <span className="status">{member.active ? "Activo" : "Desactivado"}</span>
              <button
                className="btn btn-secondary"
                disabled={busy}
                aria-label={`${member.active ? "Desactivar" : "Reactivar"} a ${memberLabel(member)}`}
                onClick={() =>
                  change(
                    member,
                    { active: !member.active },
                    member.active
                      ? `¿Desactivar a ${memberLabel(member)}? Dejará de entrar a la empresa.`
                      : `¿Reactivar a ${memberLabel(member)}?`,
                  )
                }
              >
                {member.active ? "Desactivar" : "Reactivar"}
              </button>
            </li>
          ))}
        </ul>
      )}
      <form className="form-section" onSubmit={submit}>
        <div className="section-heading">
          <div>
            <div className="eyebrow">AGREGAR USUARIO</div>
            <h2>Dar acceso</h2>
          </div>
          <span className="small muted">
            La persona inicia sesión en Coral y te comparte el identificador que ve en pantalla.
          </span>
        </div>
        <div className="fields-grid">
          <label className="wide">
            Identificador del usuario
            <input
              name="user_id"
              required
              pattern="\s*[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\s*"
              value={draft.user_id}
              onChange={(e) => setDraft({ ...draft, user_id: e.target.value })}
            />
            {fieldError("user_id")}
          </label>
          <label>
            Rol
            <select
              name="role"
              value={draft.role}
              onChange={(e) => setDraft({ ...draft, role: e.target.value as Role })}
            >
              <option value="facturador">{roleNames.facturador}</option>
              <option value="admin">{roleNames.admin}</option>
            </select>
          </label>
          <label>
            Nombre
            <input
              name="name"
              maxLength={200}
              value={draft.name}
              onChange={(e) => setDraft({ ...draft, name: e.target.value })}
            />
            {fieldError("name")}
          </label>
          <label>
            Correo
            <input
              name="email"
              type="email"
              value={draft.email}
              onChange={(e) => setDraft({ ...draft, email: e.target.value })}
            />
            {fieldError("email")}
          </label>
        </div>
        <p className="actions">
          <button className="btn btn-primary" disabled={busy}>
            Agregar usuario
            <Plus size={16} />
          </button>
        </p>
      </form>
    </>
  );
}
