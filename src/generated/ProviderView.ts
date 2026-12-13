import type { ModelSpec } from "./ModelSpec";


export type ProviderView = { id: string, name: string, protocol: string, baseUrl: string, model: string, models: Array<ModelSpec>, modelMap: { [key in string]: string }, headers: { [key in string]: string }, enabled: boolean, active: boolean, hasKey: boolean, keyHint?: string, auth: string, maxOutputTokens?: number, temperature?: number, sortIndex: number, icon?: string, iconColor?: string, websiteUrl?: string, notes?: string, createdAt: string, updatedAt: string, };
