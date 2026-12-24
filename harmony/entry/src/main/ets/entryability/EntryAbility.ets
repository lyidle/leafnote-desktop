import { UIAbility } from '@kit.AbilityKit'
import { window } from '@kit.ArkUI'
import { restoreFonts } from '../common/Fonts'
import { restoreAppearance } from '../common/Preferences'

export default class EntryAbility extends UIAbility {
  onWindowStageCreate(stage: window.WindowStage): void {
    restoreAppearance(this.context)
    stage.loadContent('pages/Index').then(() => restoreFonts(this.context))
  }
}
