/** 葫芦外形：中轴 x=0，瓜顶 y=14，腰 y=46，底 y=100，上肚半宽 15，下肚半宽 27 */
export const GOURD_PATH =
  "M0 14C9 14 15 21 15 30C15 38 8 40 8 46C8 52 27 58 27 72C27 88 15 100 0 100C-15 100 -27 88 -27 72C-27 58 -8 52 -8 46C-8 40 -15 38 -15 30C-15 21 -9 14 0 14Z"

/** 葫芦叶：叶柄在原点，叶尖朝上到 (0, -46) */
export const LEAF_PATH =
  "M0 0C-6 4 -20 4 -26 -6C-32 -16 -26 -30 -14 -36C-8 -40 -3 -42 0 -46C3 -42 8 -40 14 -36C26 -30 32 -16 26 -6C20 4 6 4 0 0Z"

/** 叶脉：从叶柄放射 */
export const LEAF_VEINS_PATH =
  "M0 0L0 -40M0 0L-19 -14M0 0L19 -14M0 -1L-12 -30M0 -1L12 -30"

/** 葫芦高光：光从左上来，上下两个瓜肚左侧各一道弧，坐标同 GOURD_PATH */
export const GOURD_SHINE_PATH =
  "M-15 59C-20 64 -22 72 -18 82M-7 21C-10 24 -11 29 -9 34"

/** 卷须：起点在原点 */
export const TENDRIL_PATH = "M0 0C9 -3 17 3 14 11C12 17 4 17 4 11C4 7 9 6 10 9"

/** 叶子或卷须的摆放：位置、旋转角度、缩放 */
export type Placement = { x: number; y: number; r: number; s: number }

/**
 * 挂着的葫芦。x、y 是挂点，stem 是蒂长，s 是缩放。
 * tone、ink 是瓜身和轮廓线里主色所占的百分比，其余是纸色；
 * alpha 是整体不透明度，shine 是高光的不透明度（0 表示不画）。
 */
export type HangingGourd = {
  x: number
  y: number
  stem: number
  s: number
  tone: number
  ink: number
  alpha: number
  shine: number
}
