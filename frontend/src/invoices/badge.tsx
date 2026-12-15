import type { Company, Status } from "../api";
import { statusName } from "./status";

export function Badge({ status, environment }: { status: Status; environment: Company["environment"] }) {
  return <span className={`status status-${status}`}>{statusName(status, environment) ?? status}</span>;
}
