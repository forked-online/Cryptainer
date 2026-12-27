// Mirrors the Rust structs. `src-tauri/src/contract.rs` writes a sample of each to
// `test/contract.ts`, so a difference fails `tsc`.

export interface Kdf {
  kdf: string;
  memory_kb: number | null;
  iterations: number;
  parallelism: number | null;
}

export interface Container {
  id: string;
  name: string;
  algo: string;
  kdf_params: Kdf;
  hint: string | null;
  tags: string | null;
  file_count: number;
  total_size: number;
  blob_sha256: string;
  created_at: string;
  modified_at: string;
  format_version: number;
}

export interface FileEntry {
  id: string;
  name: string;
  mime: string;
  size: number;
  token: string;
}

export interface Opened {
  container: Container;
  files: FileEntry[];
  complete: boolean;
}

export interface Picked {
  path: string;
  name: string;
  size: number | null;
}

export interface Chosen {
  files: Picked[];
  refused: string[];
}

export interface AuditEvent {
  id: string;
  ts: string;
  action: string;
  container_id: string | null;
  container_name: string | null;
  details: string | null;
}

export interface AppError {
  code: string;
  message: string;
}

export interface CopyResult {
  file_id: string;
  name: string;
  written_path: string | null;
  bytes: number;
  error: string | null;
}

export type JobKind = 'create' | 'edit' | 'export' | 'import' | 'copies' | 'check';

export interface JobResult {
  container?: Container;
  files?: FileEntry[];
  complete?: boolean;
  path?: string;
  imported?: string[];
  failed?: { name: string; message: string }[];
  copies?: CopyResult[];
  folder?: string;
  damaged?: string[];
  repaired?: boolean;
}

export interface Job {
  id: number;
  kind: JobKind;
  name: string;
  containerId: string | null;
  state: 'running' | 'stopping' | 'done' | 'stopped' | 'failed';
  stage: 'preparing' | 'working' | 'checking';
  done: number;
  total: number;
  filesDone: number;
  files: number;
  fileName: string;
  elapsed: number;
  remaining: number | null;
  result: JobResult | null;
  error: AppError | null;
}

export type JobSpec =
  | { kind: 'create'; name: string; password: string; kdf: Kdf; hint: string | null; tags: string | null; files: Picked[] }
  | { kind: 'edit'; id: string; password: string; remove: string[]; add: Picked[] }
  | { kind: 'export'; id: string; to: string }
  | { kind: 'import'; files: Picked[] }
  | { kind: 'copies'; id: string; files: string[]; folder: string }
  | { kind: 'check'; id: string };

export interface About {
  platform: string;
  version: string;
  mediaBase: string;
  problem: string | null;
  interrupted: { kind: string; name: string }[];
}

const argon = (memory_kb: number, iterations: number, parallelism: number): Kdf => ({
  kdf: 'argon2id',
  memory_kb,
  iterations,
  parallelism,
});

export const LEVELS = [
  { name: 'Fast', note: 'For older or slower devices', kdf: argon(16384, 1, 1) },
  { name: 'Standard', note: 'Right for almost everyone', kdf: argon(65536, 2, 1) },
  { name: 'High', note: 'Slower to unlock, harder to guess', kdf: argon(131072, 3, 1) },
  { name: 'Paranoid', note: 'Needs 256 MB of free memory to unlock', kdf: argon(262144, 4, 2) },
];
