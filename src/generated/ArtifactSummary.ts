import type { ArtifactKind } from "./ArtifactKind";


export type ArtifactSummary = { title: string, path: string, name: string, mime: string, kind: ArtifactKind, bytes: number, description?: string | null, };
