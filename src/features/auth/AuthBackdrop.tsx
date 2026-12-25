import type { CSSProperties } from "react"

import {
  GOURD_PATH,
  GOURD_SHINE_PATH,
  LEAF_PATH,
  LEAF_VEINS_PATH,
  TENDRIL_PATH,
  type HangingGourd,
  type Placement,
} from "./backdrop-shapes"

// 右上：一根竹竿，一根藤在竿上绕七个弯，每个弯底挂一个葫芦
const POLE_PATH = "M150 88L640 56M150 94L640 62M150 88C146.5 89 146.5 93 150 94"
const POLE_NODES_PATH =
  "M230 81.3V90.3M340 74.1V83.1M450 66.9V75.9M560 59.7V68.7"
const TRELLIS_VINE_PATH =
  "M600 -12C600 40 588 78.4 572 78.4C555.5 78.4 555.5 48.6 539 48.6C522.5 48.6 522.5 85.8 506 85.8C490 85.8 490 54.8 474 54.8C458 54.8 458 88.9 442 88.9C426.5 88.9 426.5 56 411 56C395.5 56 395.5 95 380 95C364.5 95 364.5 62 349 62C333.5 62 333.5 96 318 96C303 96 303 65 288 65C273 65 273 101.9 258 101.9C243.5 101.9 243.5 70.8 229 70.8C214.5 70.8 214.5 104.7 200 104.7C188 104.7 188 72.3 176 72.3"
// 叶子长在藤绕到竿上方的地方，葫芦挂在竿下方的弯底
const TRELLIS_LEAVES: Placement[] = [
  { x: 590, y: 26, r: 58, s: 0.95 },
  { x: 539, y: 48.6, r: -22, s: 1 },
  { x: 474, y: 54.8, r: 20, s: 0.92 },
  { x: 349, y: 62, r: -16, s: 1.1 },
  { x: 229, y: 70.8, r: 24, s: 0.95 },
  { x: 176, y: 72.3, r: -62, s: 0.75 },
]
const TRELLIS_TENDRILS: Placement[] = [
  { x: 604, y: 8, r: 100, s: 1.2 },
  { x: 411, y: 56, r: -70, s: 1.2 },
  { x: 288, y: 65, r: -50, s: 1.2 },
]
// 七个葫芦有远有近：近的大、颜色深、挂得低、带高光；远的小、颜色浅、半透明。
// 最大的两个放在右边，离居中的表单远
const TRELLIS_GOURDS: HangingGourd[] = [
  {
    x: 572,
    y: 78.4,
    stem: 64,
    s: 0.92,
    tone: 28,
    ink: 80,
    alpha: 0.95,
    shine: 0.6,
  },
  {
    x: 506,
    y: 85.8,
    stem: 96,
    s: 1.16,
    tone: 40,
    ink: 92,
    alpha: 1,
    shine: 0.85,
  },
  {
    x: 442,
    y: 88.9,
    stem: 28,
    s: 0.54,
    tone: 9,
    ink: 56,
    alpha: 0.78,
    shine: 0,
  },
  { x: 380, y: 95, stem: 44, s: 1.04, tone: 34, ink: 88, alpha: 1, shine: 0.8 },
  {
    x: 318,
    y: 96,
    stem: 112,
    s: 0.78,
    tone: 20,
    ink: 68,
    alpha: 0.88,
    shine: 0.45,
  },
  {
    x: 258,
    y: 101.9,
    stem: 60,
    s: 0.6,
    tone: 12,
    ink: 60,
    alpha: 0.8,
    shine: 0,
  },
  {
    x: 200,
    y: 104.7,
    stem: 20,
    s: 0.68,
    tone: 16,
    ink: 60,
    alpha: 0.82,
    shine: 0.3,
  },
]
// 浅（远）的先画，深（近）的后画，近的盖住远的；order 保留从右到左的出场顺序
const GOURDS_BACK_TO_FRONT = TRELLIS_GOURDS.map((gourd, order) => ({
  ...gourd,
  order,
})).sort((a, b) => a.tone - b.tone)

// 左下：从底边长出来的一丛藤叶
const GROUND_VINE_PATHS = [
  "M34 392C42 340 20 300 50 262C78 226 120 232 140 200C158 172 140 140 162 118C178 102 202 104 210 120C216 132 206 142 196 138C188 134 192 124 200 126",
  "M62 300C110 318 150 350 210 346C262 342 290 310 340 318C380 324 404 350 448 352",
]
const GROUND_LEAVES: Placement[] = [
  { x: 50, y: 262, r: -30, s: 1.3 },
  { x: 140, y: 200, r: 35, s: 1.15 },
  { x: 162, y: 118, r: -15, s: 0.9 },
  { x: 120, y: 330, r: 12, s: 1.05 },
  { x: 262, y: 338, r: -14, s: 1.25 },
  { x: 404, y: 336, r: 28, s: 0.9 },
]
const GROUND_TENDRILS: Placement[] = [
  { x: 92, y: 236, r: -60, s: 1.3 },
  { x: 228, y: 342, r: -100, s: 1.2 },
  { x: 330, y: 316, r: -80, s: 1.1 },
]

type VineFoliageProps = {
  leaves: Placement[]
  tendrils: Placement[]
  delay: number
}

function VineFoliage(props: VineFoliageProps) {
  return (
    <>
      {props.leaves.map((leaf, i) => (
        <g
          key={`l${leaf.x}-${leaf.y}`}
          className="gourd-fade"
          style={{ animationDelay: `${props.delay + i * 0.14}s` }}
          transform={`translate(${leaf.x} ${leaf.y}) rotate(${leaf.r}) scale(${leaf.s})`}
        >
          <path d={LEAF_PATH} className="gourd-leaf" />
          <path d={LEAF_VEINS_PATH} className="gourd-vein" />
        </g>
      ))}
      {props.tendrils.map((tendril, i) => (
        <path
          key={`t${tendril.x}-${tendril.y}`}
          d={TENDRIL_PATH}
          className="gourd-line gourd-fade"
          style={{ animationDelay: `${props.delay + 0.3 + i * 0.14}s` }}
          transform={`translate(${tendril.x} ${tendril.y}) rotate(${tendril.r}) scale(${tendril.s})`}
        />
      ))}
    </>
  )
}

/**
 * 登录页背景：米白纸底，右上一根竹竿上挂七个葫芦，左下一丛藤叶。
 * 两组装饰的宽度随屏幕收窄，避开居中的表单；左下那组在 lg 以下不显示。
 */
export function AuthBackdrop() {
  return (
    <div
      className="gourd-backdrop absolute inset-0 -z-10 overflow-hidden"
      aria-hidden="true"
    >
      <div className="gourd-grain absolute inset-0" />
      <svg
        viewBox="0 0 620 320"
        className="absolute top-0 right-0 w-[clamp(230px,calc(66vw_-_295px),560px)]"
      >
        <path d={POLE_PATH} className="gourd-line" />
        <path d={POLE_NODES_PATH} className="gourd-line" />
        <path
          d={TRELLIS_VINE_PATH}
          pathLength={1}
          className="gourd-line gourd-draw"
        />
        <VineFoliage
          leaves={TRELLIS_LEAVES}
          tendrils={TRELLIS_TENDRILS}
          delay={0.5}
        />
        {GOURDS_BACK_TO_FRONT.map((gourd) => {
          const top = gourd.y + gourd.stem
          const body = `translate(${gourd.x} ${top - 14 * gourd.s}) scale(${gourd.s})`
          return (
            <g
              key={gourd.x}
              data-testid="gourd"
              className="gourd-hang gourd-fade"
              style={
                {
                  animationDelay: `${1.1 + gourd.order * 0.18}s`,
                  "--gourd-alpha": gourd.alpha,
                  "--gourd-tone": `${gourd.tone}%`,
                  "--gourd-ink": `${gourd.ink}%`,
                  "--gourd-stem-width": 0.8 + 0.7 * gourd.s,
                } as CSSProperties
              }
            >
              <g
                className="gourd-sway"
                style={{ animationDelay: `${-gourd.order * 1.7}s` }}
              >
                <path
                  d={`M${gourd.x} ${gourd.y}C${gourd.x + 5} ${gourd.y + gourd.stem * 0.35} ${gourd.x - 5} ${gourd.y + gourd.stem * 0.7} ${gourd.x} ${top}`}
                  className="gourd-stem"
                />
                <path d={GOURD_PATH} className="gourd-fruit" transform={body} />
                {gourd.shine > 0 && (
                  <path
                    d={GOURD_SHINE_PATH}
                    className="gourd-shine"
                    opacity={gourd.shine}
                    transform={body}
                  />
                )}
              </g>
            </g>
          )
        })}
      </svg>
      <svg
        viewBox="0 0 460 380"
        className="absolute bottom-0 left-0 hidden w-[clamp(240px,calc(51vw_-_230px),400px)] lg:block"
      >
        {GROUND_VINE_PATHS.map((d) => (
          <path
            key={d}
            d={d}
            pathLength={1}
            className="gourd-line gourd-draw"
          />
        ))}
        <VineFoliage
          leaves={GROUND_LEAVES}
          tendrils={GROUND_TENDRILS}
          delay={0.8}
        />
      </svg>
    </div>
  )
}
