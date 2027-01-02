// The parts of three.js the opening scene uses. The library ships without
// types, and the community ones bring seven more packages along for one scene.
declare module 'three' {
  type Hex = string | Color
  export class Vector2 {
    constructor(x?: number, y?: number)
    x: number
    y: number
    clone(): Vector2
    add(v: Vector2): this
    sub(v: Vector2): this
    setLength(n: number): this
    distanceTo(v: Vector2): number
  }
  export class Vector3 {
    constructor(x?: number, y?: number, z?: number)
    x: number
    y: number
    z: number
    set(x: number, y: number, z: number): this
    setScalar(n: number): this
    clone(): Vector3
    sub(v: Vector3): this
    cross(v: Vector3): this
    dot(v: Vector3): number
    length(): number
    normalize(): this
    divideScalar(n: number): this
    addScaledVector(v: Vector3, n: number): this
    fromBufferAttribute(a: BufferAttribute, i: number): this
  }
  export class Color {
    constructor(c?: Hex)
    r: number
    g: number
    b: number
    copy(c: Color): this
    lerp(c: Color, t: number): this
    multiplyScalar(n: number): this
  }
  export class Object3D {
    position: Vector3
    rotation: Vector3
    scale: Vector3
    visible: boolean
    castShadow: boolean
    receiveShadow: boolean
    frustumCulled: boolean
    parent: Object3D | null
    matrix: object
    add(...o: Object3D[]): this
    lookAt(x: number, y: number, z: number): void
    traverse(f: (o: Object3D & { geometry?: BufferGeometry; material?: Material | Material[] }) => void): void
    updateMatrix(): void
  }
  export class Group extends Object3D {}
  export class Scene extends Object3D {
    background: Color | Texture | null
    environment: Texture | null
    environmentIntensity: number
  }
  export class PerspectiveCamera extends Object3D {
    constructor(fov: number, aspect: number, near: number, far: number)
    aspect: number
    updateProjectionMatrix(): void
  }
  export class BufferAttribute {
    constructor(list: Float32Array, size: number)
    count: number
    getX(i: number): number
    getY(i: number): number
    getZ(i: number): number
    setXY(i: number, x: number, y: number): this
  }
  export class BufferGeometry {
    index: object | null
    attributes: Record<'position' | 'normal' | 'uv', BufferAttribute>
    setFromPoints(p: Vector3[]): this
    setAttribute(name: string, a: BufferAttribute): this
    toNonIndexed(): BufferGeometry
    translate(x: number, y: number, z: number): this
    dispose(): void
  }
  export class PlaneGeometry extends BufferGeometry {
    constructor(w: number, h: number)
  }
  export class SphereGeometry extends BufferGeometry {
    constructor(r: number, wide: number, high: number)
  }
  export class Shape {
    constructor(points?: Vector2[])
    moveTo(x: number, y: number): this
    lineTo(x: number, y: number): this
    quadraticCurveTo(a: number, b: number, x: number, y: number): this
    absarc(x: number, y: number, r: number, from: number, to: number): this
  }
  export class ShapeGeometry extends BufferGeometry {
    constructor(s: Shape, segments: number)
  }
  export class ExtrudeGeometry extends BufferGeometry {
    constructor(s: Shape, o: Record<string, number>)
  }
  export class LatheGeometry extends BufferGeometry {
    constructor(p: Vector2[], segments: number)
  }
  export class Texture {
    colorSpace: string
    anisotropy: number
    needsUpdate: boolean
    dispose(): void
  }
  export class CanvasTexture extends Texture {
    constructor(c: HTMLCanvasElement)
  }
  export class Material {
    map?: Texture | null
    dispose(): void
  }
  type Look = Record<string, string | number | boolean | Texture | Color>
  export class MeshBasicMaterial extends Material {
    constructor(o: Look)
  }
  export class MeshStandardMaterial extends Material {
    constructor(o: Look)
  }
  export class MeshPhysicalMaterial extends MeshStandardMaterial {}
  export class ShadowMaterial extends Material {
    constructor(o: Look)
  }
  export class Mesh extends Object3D {
    constructor(g: BufferGeometry, m: Material)
    material: Material
  }
  export class InstancedMesh extends Mesh {
    constructor(g: BufferGeometry, m: Material, n: number)
    instanceMatrix: { needsUpdate: boolean }
    instanceColor: { needsUpdate: boolean } | null
    setColorAt(i: number, c: Color): void
    setMatrixAt(i: number, m: object): void
  }
  class Light extends Object3D {
    target: Object3D
    shadow: {
      camera: Record<'left' | 'right' | 'top' | 'bottom' | 'near' | 'far', number>
      mapSize: Vector2 & { set(x: number, y: number): void }
      radius: number
      blurSamples: number
      bias: number
      normalBias: number
      map: { dispose(): void } | null
    }
  }
  export class DirectionalLight extends Light {
    constructor(c: string, k: number)
  }
  export class HemisphereLight extends Light {
    constructor(sky: string, ground: string, k: number)
  }
  export class Plane {
    constructor(normal: Vector3, constant: number)
    constant: number
  }
  export type Hit = { object: Object3D }
  export class Raycaster {
    ray: { intersectPlane(p: Plane, out: Vector3): Vector3 | null }
    setFromCamera(at: { x: number; y: number }, c: PerspectiveCamera): void
    intersectObjects(o: Object3D[], deep: boolean): Hit[]
  }
  export class WebGLRenderer {
    constructor(o: { canvas: HTMLCanvasElement; context: WebGL2RenderingContext })
    shadowMap: { enabled: boolean; type: number }
    toneMapping: number
    setPixelRatio(n: number): void
    setSize(w: number, h: number, style: boolean): void
    setAnimationLoop(f: ((ms: number) => void) | null): void
    render(s: Scene, c: PerspectiveCamera): void
    dispose(): void
    forceContextLoss(): void
  }
  export class PMREMGenerator {
    constructor(r: WebGLRenderer)
    fromScene(s: Scene, blur: number): { texture: Texture; dispose(): void }
    dispose(): void
  }
  export const SRGBColorSpace: string
  export const DoubleSide: number
  export const VSMShadowMap: number
  export const NeutralToneMapping: number
}
