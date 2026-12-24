import { common } from '@kit.AbilityKit'
import { text } from '@kit.ArkGraphics2D'
import nativeApp from 'libnativeapp.so'
import { interfaceStore } from './Preferences'

export const WENKAI = 'LXGW WenKai'
export const MOCHI = 'Mochi Mono'
const loaded = new Set<string>()

// Only load the faces actually requested by the interface or lyrics.
async function loadFont(ctx: common.UIAbilityContext, family: string): Promise<void> {
  if (loaded.has(family)) {
    return
  }
  const fonts = text.FontCollection.getGlobalInstance()
  if (!await nativeApp.loadFont(ctx.resourceManager, family === MOCHI)) {
    throw new Error('字体解压失败')
  }
  // A valid layout can still be using a fallback. Check the actual face before committing the choice.
  const builder = new text.ParagraphBuilder({}, fonts)
  builder.pushStyle({ fontFamilies: [family], fontSize: 16 })
  builder.addText('M')
  const sample = builder.build()
  await sample.layout(64)
  const face = sample.getTextLines()[0].getGlyphRuns()[0].getFont().getTypeface()
  const actual = face.getFamilyName()
  const localized = family === WENKAI && (actual === '霞鹜文楷' || actual === '霞鶩文楷')
  if (actual !== family && !localized) {
    throw new Error('字体加载失败')
  }
  loaded.add(family)
}

export async function restoreFonts(ctx: common.UIAbilityContext): Promise<void> {
  AppStorage.setOrCreate('fontBusy', true)
  AppStorage.setOrCreate('fontIssue', '')
  try {
    const prefs = interfaceStore(ctx)
    for (const key of ['uiFont']) {
      const family = prefs.getSync(key, WENKAI) === MOCHI ? MOCHI : WENKAI
      try {
        await loadFont(ctx, family)
        AppStorage.setOrCreate(key, family)
      } catch (e) {
        AppStorage.setOrCreate('fontIssue', '字体加载失败，请重新选择。')
      }
    }
  } catch (e) {
    AppStorage.setOrCreate('fontIssue', '无法读取字体设置，请重新选择。')
  } finally {
    AppStorage.setOrCreate('fontBusy', false)
  }
}

export async function selectFont(ctx: common.UIAbilityContext, key: string, index: number): Promise<void> {
  if (AppStorage.get<boolean>('fontBusy')) {
    return
  }
  const family = index === 1 ? MOCHI : WENKAI
  AppStorage.setOrCreate('fontBusy', true)
  AppStorage.setOrCreate('fontIssue', '')
  try {
    await loadFont(ctx, family)
    const prefs = interfaceStore(ctx)
    const previous = prefs.getSync(key, WENKAI)
    prefs.putSync(key, family)
    try {
      await prefs.flush()
    } catch (e) {
      prefs.putSync(key, previous)
      throw new Error('字体设置保存失败')
    }
    AppStorage.setOrCreate(key, family)
  } catch (e) {
    AppStorage.setOrCreate('fontIssue', loaded.has(family) ? '字体设置保存失败，请重试。' : '字体加载失败，请重试。')
  } finally {
    AppStorage.setOrCreate('fontBusy', false)
  }
}
