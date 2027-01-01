import { useEffect, useId, useRef, useState } from "react";
import { ApiError } from "./api";
import { deleteCompanyLogo, getCompanyLogo, uploadCompanyLogo } from "./admin-api";
import { hasImageSignature, readImageSize } from "./image-header";
import type { ImageSize } from "./image-header";

const maxLogoBytes = 1024 * 1024;
const maxLogoSide = 4096;
const allowedTypes = ["image/png", "image/jpeg"];
const oversizedMessage =
  "La imagen mide más de 4096 píxeles por lado. Elige una más pequeña.";
const unreadableMessage = "No pudimos abrir la imagen. Puede estar dañada; elige otra.";

export type LogoChange = { kind: "upload"; file: File } | { kind: "remove" };

export interface LogoFailure {
  companyId: string;
  change: LogoChange;
  message: string;
}

type StoredLogo =
  | { status: "loading" | "absent" | "failed" }
  | { status: "present"; image: Blob };

const exceedsMaxSide = ({ width, height }: ImageSize) =>
  width > maxLogoSide || height > maxLogoSide;

async function findLogoProblem(file: File): Promise<string> {
  if (file.size === 0) return "El archivo está vacío. Elige otra imagen.";
  if (file.size > maxLogoBytes) return "La imagen pesa más de 1 MiB. Elige una más liviana.";
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (!allowedTypes.includes(file.type) || !hasImageSignature(bytes))
    return "El archivo no es una imagen PNG o JPEG. Elige otro.";
  const declaredSize = readImageSize(bytes);
  if (!declaredSize) return unreadableMessage;
  if (exceedsMaxSide(declaredSize)) return oversizedMessage;
  const bitmap = await createImageBitmap(file);
  const decodedSize = { width: bitmap.width, height: bitmap.height };
  bitmap.close();
  return exceedsMaxSide(decodedSize) ? oversizedMessage : "";
}

const checkLogo = (file: File) => findLogoProblem(file).catch(() => unreadableMessage);

interface LogoMutation {
  companyId: string | null;
}

export function useLogoMutations() {
  const [inFlight, setInFlight] = useState<LogoMutation[]>([]);
  const [failures, setFailures] = useState<Record<string, LogoFailure | null>>({});
  return {
    isInFlight: (companyId: string | null) =>
      inFlight.some((mutation) => mutation.companyId === companyId),
    failureOf: (companyId: string) => failures[companyId] ?? null,
    setFailure: (companyId: string, failure: LogoFailure | null) =>
      setFailures((current) => ({ ...current, [companyId]: failure })),
    async track<T>(companyId: string | null, write: () => Promise<T>): Promise<T> {
      const mutation = { companyId };
      setInFlight((current) => [...current, mutation]);
      try {
        return await write();
      } finally {
        setInFlight((current) => current.filter((other) => other !== mutation));
      }
    },
  };
}

export type LogoMutations = ReturnType<typeof useLogoMutations>;

function useObjectUrl(blob: Blob | null) {
  const [url, setUrl] = useState("");
  useEffect(() => {
    if (!blob) return;
    const created = URL.createObjectURL(blob);
    setUrl(created);
    return () => {
      URL.revokeObjectURL(created);
      setUrl("");
    };
  }, [blob]);
  return url;
}

function useStoredLogo(companyId: string | null) {
  const [stored, setStored] = useState<StoredLogo>({ status: companyId ? "loading" : "absent" });
  const [attempt, setAttempt] = useState(0);
  const latestRequest = useRef(0);
  useEffect(() => {
    if (!companyId) return;
    const request = ++latestRequest.current;
    const settle = (value: StoredLogo) => {
      if (request === latestRequest.current) setStored(value);
    };
    setStored({ status: "loading" });
    getCompanyLogo(companyId)
      .then((image) =>
        settle(
          allowedTypes.includes(image.type) ? { status: "present", image } : { status: "failed" },
        ),
      )
      .catch((e) =>
        settle({
          status: e instanceof ApiError && e.code === "logo_not_found" ? "absent" : "failed",
        }),
      );
    return () => {
      latestRequest.current++;
    };
  }, [companyId, attempt]);
  return {
    stored,
    replaceStored(value: StoredLogo) {
      latestRequest.current++;
      setStored(value);
    },
    reload: () => setAttempt((current) => current + 1),
  };
}

export function useCompanyLogo(companyId: string | null, failure: LogoFailure | null) {
  const { stored, replaceStored, reload } = useStoredLogo(companyId);
  const [chosenChange, setChosenChange] = useState<LogoChange | null>(null);
  const change = chosenChange ?? failure?.change ?? null;
  const [problem, setProblem] = useState("");
  const [checking, setChecking] = useState(false);
  const latestCheck = useRef(0);

  async function choose(file: File): Promise<boolean> {
    const check = ++latestCheck.current;
    setChecking(true);
    const found = await checkLogo(file);
    if (check !== latestCheck.current) return false;
    setChecking(false);
    setProblem(found);
    if (found) return false;
    setChosenChange({ kind: "upload", file });
    return true;
  }

  function changeTo(next: LogoChange | null) {
    latestCheck.current++;
    setChecking(false);
    setProblem("");
    setChosenChange(next);
  }

  async function save(
    savedCompanyId: string,
    change: LogoChange,
  ): Promise<LogoFailure | null> {
    setProblem("");
    try {
      if (change.kind === "upload") {
        await uploadCompanyLogo(savedCompanyId, change.file);
        replaceStored({ status: "present", image: change.file });
      } else if (stored.status !== "absent") {
        await deleteCompanyLogo(savedCompanyId);
        replaceStored({ status: "absent" });
      }
      setChosenChange(null);
      return null;
    } catch (e) {
      return { companyId: savedCompanyId, change, message: (e as Error).message };
    }
  }

  return { stored, reload, change, problem, checking, choose, changeTo, save };
}

export type CompanyLogo = ReturnType<typeof useCompanyLogo>;

export function LogoFailureNotice({
  failure,
  busy,
  onRetry,
}: {
  failure: LogoFailure;
  busy: boolean;
  onRetry: () => void;
}) {
  const uploading = failure.change.kind === "upload";
  return (
    <div role="alert" className="notice error">
      <p>
        Los datos de la empresa quedaron guardados, pero no pudimos{" "}
        {uploading ? "subir" : "quitar"} el logo. {failure.message}
      </p>
      <button type="button" className="btn btn-secondary" disabled={busy} onClick={onRetry}>
        {uploading ? "Reintentar solo el logo" : "Reintentar quitar el logo"}
      </button>
    </div>
  );
}

function PreviousLogo({ url }: { url: string }) {
  const [broken, setBroken] = useState(false);
  return broken ? (
    <p className="small muted">
      Hay un logo anterior guardado, pero no pudimos mostrarlo. Se conserva hasta que lo quites.
    </p>
  ) : (
    <img
      className="logo-preview"
      src={url}
      alt="Logo anterior de la empresa"
      referrerPolicy="no-referrer"
      onError={() => setBroken(true)}
    />
  );
}

export function LogoField({
  logo,
  previousUrl,
  serverError,
  busy,
  onChanged,
}: {
  logo: CompanyLogo;
  previousUrl: string | null;
  serverError?: string;
  busy: boolean;
  onChanged: () => void;
}) {
  const inputId = useId();
  const limitsId = useId();
  const problemId = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  const { stored, change } = logo;
  const selected = change?.kind === "upload" ? change.file : null;
  const removing = change?.kind === "remove";
  const storedImage = stored.status === "present" ? stored.image : null;
  const previewUrl = useObjectUrl(selected ?? (removing ? null : storedImage));
  const showsPrevious = !change && stored.status === "absent" && previousUrl !== null;
  const hasSavedLogo = storedImage !== null || showsPrevious;
  const problem = logo.problem || serverError;

  function changeTo(next: LogoChange | null) {
    logo.changeTo(next);
    onChanged();
    inputRef.current?.focus();
  }

  return (
    <div className="logo-field">
      <label htmlFor={inputId}>Logo de la empresa (opcional)</label>
      <p id={limitsId} className="small muted">
        Imagen PNG o JPEG, de hasta 1 MiB y 4096 píxeles por lado.
      </p>
      {previewUrl && (
        <img
          className="logo-preview"
          src={previewUrl}
          alt={selected ? "Vista previa del logo" : "Logo actual de la empresa"}
        />
      )}
      {showsPrevious && <PreviousLogo url={previousUrl} />}
      {selected && (
        <p className="small muted">
          {selected.name}. Se subirá cuando guardes.
        </p>
      )}
      {removing && <p className="small muted">El logo se quitará cuando guardes.</p>}
      {!change && stored.status === "loading" && (
        <p className="small muted">Cargando el logo…</p>
      )}
      {!change && stored.status === "failed" && (
        <p className="small muted">
          No pudimos mostrar el logo guardado. No cambia si guardas otros datos.
        </p>
      )}
      <div className="logo-actions">
        <input
          ref={inputRef}
          id={inputId}
          className="sr-only"
          type="file"
          accept={allowedTypes.join(",")}
          aria-describedby={[limitsId, problem ? problemId : ""].filter(Boolean).join(" ")}
          disabled={busy}
          onChange={async (e) => {
            const file = e.target.files?.[0];
            e.target.value = "";
            if (file && (await logo.choose(file))) onChanged();
          }}
        />
        <label htmlFor={inputId} className="btn btn-secondary">
          {selected || hasSavedLogo ? "Reemplazar imagen" : "Elegir imagen"}
        </label>
        {selected && (
          <button
            type="button"
            className="btn btn-secondary"
            disabled={busy}
            onClick={() => changeTo(null)}
          >
            Descartar imagen elegida
          </button>
        )}
        {!change && hasSavedLogo && (
          <button
            type="button"
            className="btn btn-secondary"
            disabled={busy}
            onClick={() => changeTo({ kind: "remove" })}
          >
            Quitar logo
          </button>
        )}
        {removing && (
          <button
            type="button"
            className="btn btn-secondary"
            disabled={busy}
            onClick={() => changeTo(null)}
          >
            Conservar logo
          </button>
        )}
        {!change && stored.status === "failed" && (
          <button type="button" className="btn btn-secondary" disabled={busy} onClick={logo.reload}>
            Volver a cargar el logo
          </button>
        )}
      </div>
      {problem && (
        <small id={problemId} className="field-error" role="alert">
          {problem}
        </small>
      )}
    </div>
  );
}
