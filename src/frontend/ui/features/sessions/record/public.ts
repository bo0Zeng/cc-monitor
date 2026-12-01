// 对别的功能的公开面（这一块里别的功能要用的件只经这一份引，`tests/frontend/ui/feature-edges.vitest.ts` 判）：只转出、不写逻辑，没人要的不转。
export { readRecordDrift } from "./record-reads";
export { NO_RUNS, runLabel, runLastText, runStateMark, runStateText } from "./runs";
export type { RunTable } from "./runs";
