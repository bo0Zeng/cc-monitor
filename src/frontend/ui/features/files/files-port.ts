// files 交给别的功能的口的实体：在文件窗口里打开那台的一处（落点见 `file-window.ts`）。
import type { FilesPort } from "../../ui-feature";
import { openFileWindow } from "./file-window";

export const FILES_PORT: FilesPort = { openFileWindow };
