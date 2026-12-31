export const adminViews = [
  ["company", "Empresa"],
  ["users", "Usuarios"],
  ["token", "Conexión Matías"],
] as const;

export type AdminView = (typeof adminViews)[number][0];

export type View = "list" | "form" | "detail" | "history" | AdminView;

export const isAdminView = (view: string): view is AdminView => adminViews.some(([key]) => key === view);
