package com.megaboomblaster.visualizer.render

/** Frame delta in seconds, bounded after pauses or slow frames. */
internal class FrameClock {
    private var lastFrameNs = 0L
    fun reset() { lastFrameNs = 0L }
    fun tick(nowNs: Long): Float {
        val dt = if (lastFrameNs == 0L) 1f / 60f
            else ((nowNs - lastFrameNs) * 1e-9f).coerceIn(0.001f, 0.05f)
        lastFrameNs = nowNs
        return dt
    }
}
