export function errorText(error: unknown): string {
  return typeof error === "string" ? error : String(error);
}
