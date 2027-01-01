import { reportError } from './bridge'
import './design.css'
import './app.css'
import './buddy/work.css'
import './buddy/native.css'
import './board/board.css'
import './board/boxes.css'
import './board/near.css'
import './board/content.css'
import { start } from './app'
import { tr } from './i18n'
import { smoke } from './smoke'

void start().then(smoke, (error) => {
  reportError('startup', error)
  const root = document.getElementById('root')
  if (root)
    root.textContent = typeof error === 'string' ? error : tr("Couldn't open Vibemon. Restart the app.")
})
