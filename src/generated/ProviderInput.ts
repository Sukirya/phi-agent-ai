import type { ModelSpec } from "./ModelSpec";


export type ProviderInput = { id: string | null, name: string | null, protocol: string | null, baseUrl: string | null,

apiKey: string | null, model: string | null, models: Array<ModelSpec> | null, modelMap: { [key in string]: string } | null, auth: string | null, headers: { [key in string]: string } | null, maxOutputTokens: number | null, temperature: number | null,

clearMaxOutputTokens: boolean, clearTemperature: boolean, enabled: boolean | null, sortIndex: number | null, icon: string | null, iconColor: string | null, websiteUrl: string | null, notes: string | null, };
