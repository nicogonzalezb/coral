import type { Navigation } from "../app/use-navigation";
import { adminViews } from "./admin-views";

export function AdminNav({ navigation }: { navigation: Navigation }) {
  return (
    <div className="admin-nav" role="navigation" aria-label="Configuración">
      {adminViews.map(([key, label]) => (
        <button
          key={key}
          className="btn btn-ghost"
          aria-current={navigation.view === key ? "page" : undefined}
          disabled={navigation.view === "form"}
          onClick={() => navigation.showAdmin(key)}
        >
          {label}
        </button>
      ))}
    </div>
  );
}
