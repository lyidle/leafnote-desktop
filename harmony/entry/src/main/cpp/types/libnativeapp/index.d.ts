import { resourceManager } from '@kit.LocalizationKit'

export const request: (operation: string, value: string, extra: string, number: number) => string
export const loadFont: (resources: resourceManager.ResourceManager, mochi: boolean) => Promise<boolean>
