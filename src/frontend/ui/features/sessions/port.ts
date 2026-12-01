// sessions 交给别的功能的口，实体在 `sessions-port.ts`。
import type { UiPorts } from "../../ui-feature";
import { SESSIONS_PORT } from "./sessions-port";

export const port: UiPorts = { name: "sessions", sessions: SESSIONS_PORT };
