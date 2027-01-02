// Puts the opening scene on the page: the renderer, the frames and the hand.
// It is loaded only when the scene is shown, because the 3D library is large.
import * as T from 'three'
import { damp } from './art'
import { Face } from './face'
import { feeding, type Hand } from './feeding'
import { Time, room, setCalm, sound } from './kit'

export type Opening = {
  calm: boolean
  /** The person is through. */
  done: () => void
  /** The picture is gone, for example because the graphics driver restarted. */
  lost: () => void
  /** Words for the button that turns the sound on, and off again. */
  sound: [string, string]
}
type Scene = ReturnType<typeof feeding> & { scene: T.Scene; cam: T.PerspectiveCamera; time: Time }

/** A graphics card imitated by the processor draws a few pictures a second. */
const imitated = /swiftshader|llvmpipe|softpipe|software|basic render/i
/** Throws where there is no 3D, or only an imitation of it. */
export function open(root: HTMLElement, o: Opening): () => void {
  setCalm(o.calm)
  const canvas = document.createElement('canvas')
  // Asked for here and not by the library, which reports a computer without 3D as an error.
  const card = canvas.getContext('webgl2', {
    alpha: false,
    antialias: true,
    powerPreference: 'high-performance',
    failIfMajorPerformanceCaveat: true,
  })
  const named = card?.getExtension('WEBGL_debug_renderer_info')
  if (!card || imitated.test(String(card.getParameter(named ? named.UNMASKED_RENDERER_WEBGL : card.RENDERER)))) {
    card?.getExtension('WEBGL_lose_context')?.loseContext()
    throw new Error('no graphics card')
  }
  const gl = new T.WebGLRenderer({ canvas, context: card })
  gl.shadowMap.enabled = true
  gl.shadowMap.type = T.VSMShadowMap
  gl.toneMapping = T.NeutralToneMapping
  canvas.setAttribute('aria-hidden', 'true')
  root.prepend(canvas)
  const face = new Face(root.querySelector('.itUi') as HTMLElement)
  const light = room(gl)
  const ray = new T.Raycaster()
  const hand: Hand = { x: 0, y: 0, px: 0, py: 0 }
  const goal = { x: 0, y: 0 }
  let now: Scene | null = null
  let [last, clock, slow, sharp] = [0, 0, 0, 2]
  let pressed = false
  let left = false

  const clear = () => {
    now?.time.stop()
    now?.scene.traverse((x) => {
      x.geometry?.dispose()
      for (const m of [x.material].flat()) {
        m?.map?.dispose()
        m?.dispose()
      }
    })
    now = null
  }
  function size() {
    const [w, h] = [root.clientWidth, root.clientHeight]
    if (!w || !h || !now) return
    gl.setPixelRatio(Math.min(devicePixelRatio, sharp))
    gl.setSize(w, h, false)
    now.cam.aspect = w / h
    now.size(w, h)
    now.cam.updateProjectionMatrix()
  }
  function begin() {
    clear()
    const [scene, cam, time] = [new T.Scene(), new T.PerspectiveCamera(30, 1, 0.1, 120), new Time()]
    scene.environment = light.texture
    scene.environmentIntensity = 0.55
    const play = feeding({
      scene,
      cam,
      time,
      face,
      hand,
      hit: (list) => {
        ray.setFromCamera(hand, cam)
        return ray.intersectObjects(list, true)[0]
      },
      on: (plane, out) => {
        ray.setFromCamera(hand, cam)
        return ray.ray.intersectPlane(plane, out)
      },
      high: () => root.clientHeight,
      again: begin,
      done: () => {
        sound.yes()
        o.done()
      },
    })
    now = { ...play, scene, cam, time }
    size()
    void play.start()
  }
  function frame(ms: number) {
    const gap = (ms - last) / 1000
    last = ms
    if (!now) return
    // Too much for this computer: less sharp first, then without shadows, and
    // in the end without 3D. A longer gap is a window nobody looked at.
    if (gap < 1.5) slow = Math.max(0, slow + (gap > (sharp < 1 ? 0.08 : 0.034) ? gap : -gap))
    if (slow > 2.5) {
      slow = 0
      if (sharp < 1) return o.lost()
      sharp = sharp > 1 ? 1 : 0.75
      if (sharp < 1) {
        gl.shadowMap.enabled = false
        now.scene.traverse((x) => void (x.castShadow = false))
      }
      size()
    }
    const dt = Math.min(gap, 0.05)
    clock += dt
    // A hand that jumped is followed, not chased.
    if (!pressed) {
      hand.x = damp(hand.x, goal.x, 30, dt)
      hand.y = damp(hand.y, goal.y, 30, dt)
    }
    now.time.run(dt)
    const cursor = now.tick(dt, clock)
    if (canvas.style.cursor !== cursor) canvas.style.cursor = cursor
    gl.render(now.scene, now.cam)
  }

  const where = (e: PointerEvent) => {
    const box = canvas.getBoundingClientRect()
    hand.px = e.clientX - box.left
    hand.py = e.clientY - box.top
    goal.x = (hand.px / box.width) * 2 - 1
    goal.y = 1 - (hand.py / box.height) * 2
    if (pressed || e.type !== 'pointermove') Object.assign(hand, goal)
  }
  root.addEventListener('pointermove', where)
  canvas.addEventListener('pointerdown', (e) => {
    if (e.button) return
    where(e)
    pressed = true
    canvas.setPointerCapture(e.pointerId)
    now?.down()
  })
  for (const end of ['pointerup', 'pointercancel'] as const)
    canvas.addEventListener(end, (e) => {
      if (!pressed) return
      where(e)
      pressed = false
      now?.up()
    })
  canvas.addEventListener('webglcontextlost', (e) => {
    e.preventDefault()
    if (!left) o.lost()
  })
  const noise = root.querySelector<HTMLButtonElement>('.itSound')
  if (noise) {
    noise.hidden = false
    noise.onclick = () => {
      sound.set(!sound.on)
      noise.textContent = o.sound[sound.on ? 1 : 0]
      sound.pop(2)
    }
  }
  const fitted = new ResizeObserver(size)
  fitted.observe(root)
  begin()
  gl.setAnimationLoop(frame)
  return () => {
    left = true
    gl.setAnimationLoop(null)
    fitted.disconnect()
    root.removeEventListener('pointermove', where)
    clear()
    light.dispose()
    sound.end()
    if (noise) noise.hidden = true
    gl.dispose()
    gl.forceContextLoss()
    canvas.remove()
  }
}
