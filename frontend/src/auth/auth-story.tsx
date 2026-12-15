import type { ReactNode } from "react";
import { Logo } from "../layout/logo";

export function AuthStory({
  eyebrow,
  title,
  lead,
  children,
}: {
  eyebrow: string;
  title: ReactNode;
  lead: string;
  children?: ReactNode;
}) {
  return (
    <div className="login-story">
      <Logo />
      <span className="eyebrow">{eyebrow}</span>
      <h1>{title}</h1>
      <p>{lead}</p>
      {children}
    </div>
  );
}
