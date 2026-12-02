import { useId } from 'react'
import type { ProductionCallout, VisualDirection } from '../lib/productionSpecification'
import { getCalloutAnimationState, getCalloutPresetStyle } from '../lib/calloutAnimation'

interface CalloutAnimatorProps {
  callout: ProductionCallout
  frame: number
  width: number
  height: number
  sceneStartFrame: number
  sceneEndFrame: number
  fps: number
  visualDirection: VisualDirection
}

export function CalloutAnimator({
  callout,
  frame,
  width,
  height,
  sceneStartFrame,
  sceneEndFrame,
  fps,
  visualDirection,
}: CalloutAnimatorProps) {
  const maskId = `callout-reveal-${useId().replaceAll(':', '')}`
  const state = getCalloutAnimationState(callout, frame, sceneStartFrame, sceneEndFrame, fps)
  const presetStyle = getCalloutPresetStyle(visualDirection.animationPreset)
  const points = callout.path.length > 1 ? callout.path : [callout.anchor, callout.lineEnd]
  const pathData = points
    .map((point, index) => `${index === 0 ? 'M' : 'L'} ${point.x * width} ${point.y * height}`)
    .join(' ')
  const strokeWidth = Math.max(1.4, width * 0.002)
  const focusRadius = Math.max(3, width * 0.006)
  const labelX = callout.label.x * width
  const labelY = callout.label.y * height
  const labelWidth = callout.label.width * width
  const labelHeight = callout.label.height * height
  const labelFontSize = Math.max(14, Math.min(28, labelHeight * 0.4))
  const textTransform = visualDirection.typographyDetails.casing === 'uppercase'
    ? 'uppercase'
    : visualDirection.typographyDetails.casing === 'title'
      ? 'capitalize'
      : 'none'

  return (
    <g opacity={state.opacity}>
      <defs>
        <mask height={height} id={maskId} maskUnits="userSpaceOnUse" width={width}>
          <path
            d={pathData}
            fill="none"
            pathLength={1}
            stroke="white"
            strokeDasharray={`${state.lineProgress} 1`}
            strokeLinecap="round"
            strokeWidth={strokeWidth * 3}
          />
        </mask>
      </defs>
      {presetStyle.pulse && state.pulseOpacity > 0 && (
        <circle
          cx={callout.anchor.x * width}
          cy={callout.anchor.y * height}
          fill="none"
          opacity={state.pulseOpacity}
          r={focusRadius * (1 + state.pulseProgress * 2.5)}
          stroke={visualDirection.paletteDetails.accent}
          strokeWidth={strokeWidth}
        />
      )}
      <path
        d={pathData}
        fill="none"
        mask={`url(#${maskId})`}
        pathLength={1}
        stroke={visualDirection.paletteDetails.accent}
        strokeDasharray={presetStyle.dashArray ?? undefined}
        strokeLinecap="round"
        strokeLinejoin="round"
        strokeWidth={strokeWidth}
        style={presetStyle.glow
          ? { filter: `drop-shadow(0 0 ${strokeWidth * 2}px ${visualDirection.paletteDetails.accent})` }
          : undefined}
      />
      <circle
        cx={callout.anchor.x * width}
        cy={callout.anchor.y * height}
        fill={visualDirection.paletteDetails.accent}
        opacity={state.focusOpacity}
        r={focusRadius}
      />
      <g
        opacity={state.labelProgress}
        transform={`translate(0 ${(1 - state.labelProgress) * labelHeight * 0.3})`}
      >
        <rect
          fill={visualDirection.paletteDetails.primary}
          fillOpacity={0.94}
          height={labelHeight}
          rx={Math.max(3, labelHeight * 0.12)}
          stroke={visualDirection.paletteDetails.accent}
          strokeWidth={strokeWidth}
          width={labelWidth}
          x={labelX}
          y={labelY}
        />
        <text
          dominantBaseline="middle"
          fill={visualDirection.paletteDetails.secondary}
          fontFamily={visualDirection.typographyDetails.fontFamily}
          fontSize={labelFontSize}
          fontWeight={visualDirection.typographyDetails.weight === 'bold' ? 700 : 500}
          textAnchor="middle"
          textLength={Math.max(1, labelWidth - strokeWidth * 8)}
          lengthAdjust="spacingAndGlyphs"
          x={labelX + labelWidth / 2}
          y={labelY + labelHeight / 2}
          style={{
            textTransform,
            letterSpacing: visualDirection.typographyDetails.casing === 'uppercase' ? '0.04em' : undefined,
          }}
        >
          {callout.text}
        </text>
      </g>
    </g>
  )
}
