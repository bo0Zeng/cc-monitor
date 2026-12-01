// files 交给别的功能的口，实体在 `files-port.ts`。
import type { UiPorts } from "../../ui-feature";
import { FILES_PORT } from "./files-port";

export const port: UiPorts = { name: "files", files: FILES_PORT };
