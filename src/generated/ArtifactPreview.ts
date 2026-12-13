import type { ArtifactKind } from "./ArtifactKind";


export type ArtifactPreview = { path: string, absolutePath: string, name: string, mime: string, kind: ArtifactKind, bytes: number, content: string, truncated: boolean, };
