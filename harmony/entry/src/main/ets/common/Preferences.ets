import { common, ConfigurationConstant } from '@kit.AbilityKit'
import { preferences } from '@kit.ArkData'

export function interfaceStore(ctx: common.UIAbilityContext): preferences.Preferences {
  return preferences.getPreferencesSync(ctx, { name: 'interface' })
}

export function appearance(ctx: common.UIAbilityContext): number {
  return interfaceStore(ctx).getSync('appearance', 0) as number
}

export function restoreAppearance(ctx: common.UIAbilityContext): void {
  const value = appearance(ctx)
  const modes = [ConfigurationConstant.ColorMode.COLOR_MODE_NOT_SET, ConfigurationConstant.ColorMode.COLOR_MODE_LIGHT,
    ConfigurationConstant.ColorMode.COLOR_MODE_DARK]
  ctx.getApplicationContext().setColorMode(modes[value])
}

export function saveAppearance(ctx: common.UIAbilityContext, value: number): void {
  const prefs = interfaceStore(ctx)
  prefs.putSync('appearance', value)
  prefs.flush()
  restoreAppearance(ctx)
}
