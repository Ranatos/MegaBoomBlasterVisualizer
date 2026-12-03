package com.megaboomblaster.visualizer.render

import android.content.Context
import com.megaboomblaster.visualizer.R
import android.media.AudioManager
import android.opengl.GLES20 as GL
import android.opengl.GLSurfaceView
import android.view.Choreographer
import java.nio.ByteBuffer
import java.nio.ByteOrder
import javax.microedition.khronos.egl.EGL10
import javax.microedition.khronos.egl.EGLDisplay
import javax.microedition.khronos.egl.EGLConfig
import javax.microedition.khronos.opengles.GL10

internal object RustBridge {
    init{System.loadLibrary("boom")}
    @JvmStatic external fun create():Long
    @JvmStatic external fun text(handle:Long,title:String,caption:String)
    @JvmStatic external fun destroy(handle:Long)
    @JvmStatic external fun buffer(handle:Long):ByteBuffer
    @JvmStatic external fun frame(handle:Long,packet:FloatArray,dt:Float):Int
}

/** Thin GL ES 2 adapter; all geometry and per-frame behavior are supplied by Rust. */
class RustVisualizerView(context:Context,private val feed:LiveAudioFeed,private val smoothingEnabled:Boolean=true):GLSurfaceView(context){
    @Volatile var config=defaultConfig()
    @Volatile var title=context.getString(R.string.default_title)
    @Volatile var caption=context.getString(R.string.default_caption)
    var targetFps=60
    private var scheduling=false
    private var nextFrame=0L
    private val clock=object:Choreographer.FrameCallback {
        override fun doFrame(time:Long){
            if(!scheduling)return
            if(time+200000L>=nextFrame){requestRender();nextFrame+=1_000_000_000L/targetFps;if(nextFrame<time-20_000_000L)nextFrame=time+1_000_000_000L/targetFps}
            Choreographer.getInstance().postFrameCallback(this)
        }
    }
    override fun onResume(){super.onResume();if(!scheduling){scheduling=true;nextFrame=0;Choreographer.getInstance().postFrameCallback(clock)}}
    override fun onPause(){scheduling=false;Choreographer.getInstance().removeFrameCallback(clock);super.onPause()}
    @Volatile var gpuInfo=""
    private val renderer=Adapter()
    init{setEGLContextClientVersion(2);setEGLConfigChooser(SmoothConfigChooser(smoothingEnabled));preserveEGLContextOnPause=true;setRenderer(renderer);renderMode=RENDERMODE_WHEN_DIRTY;keepScreenOn=true}
    override fun onDetachedFromWindow(){super.onDetachedFromWindow();renderer.dispose()}
    private inner class Adapter:Renderer{
        private var handle=RustBridge.create()
        private val vertices=RustBridge.buffer(handle).order(ByteOrder.nativeOrder()).asFloatBuffer()
        private val packet=FloatArray(FRAME_PACKET_LEN)
        private val fps=FrameClock()
        private val audio=context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
        private var lastTitle="";private var lastCaption=""
        private var maxVolume=15
        private var samples=0
        private var edgeProgram=0
        private var framebuffer=0;private var texture=0
        private var width=1;private var height=1
        private var viewportX=0;private var viewportY=0;private var viewportW=1;private var viewportH=1
        private val screen=ByteBuffer.allocateDirect(32).order(ByteOrder.nativeOrder()).asFloatBuffer().apply {
            put(floatArrayOf(-1f,-1f,1f,-1f,-1f,1f,1f,1f));position(0)
        }
        private var program=0;private var frameUniform=0;private var pos=0;private var color=0;private var volume=0;private var volumeTime=0L
        private fun shader(type:Int,code:String):Int {
            val id=GL.glCreateShader(type);GL.glShaderSource(id,code);GL.glCompileShader(id)
            val ok=IntArray(1);GL.glGetShaderiv(id,GL.GL_COMPILE_STATUS,ok,0)
            check(ok[0]!=0){GL.glGetShaderInfoLog(id)};return id
        }
        override fun onSurfaceCreated(gl:GL10?,cfg:EGLConfig?){
            val vs=shader(GL.GL_VERTEX_SHADER,"attribute vec2 aPos;attribute vec4 aColor;uniform vec4 uFrame;varying lowp vec4 vColor;void main(){vec2 p=(aPos-uFrame.xy)/uFrame.zw;gl_Position=vec4(p.x*2.0-1.0,1.0-p.y*2.0,0.0,1.0);vColor=aColor;}")
            val fs=shader(GL.GL_FRAGMENT_SHADER,"precision mediump float;varying lowp vec4 vColor;void main(){gl_FragColor=vColor;}")
            program=GL.glCreateProgram();GL.glAttachShader(program,vs);GL.glAttachShader(program,fs);GL.glLinkProgram(program)
            val ok=IntArray(1);GL.glGetProgramiv(program,GL.GL_LINK_STATUS,ok,0);check(ok[0]!=0){GL.glGetProgramInfoLog(program)}
            GL.glDeleteShader(vs);GL.glDeleteShader(fs);pos=GL.glGetAttribLocation(program,"aPos");color=GL.glGetAttribLocation(program,"aColor")
            frameUniform=GL.glGetUniformLocation(program,"uFrame");GL.glUseProgram(program)
            GL.glUniform4f(frameUniform,FRAME_LEFT,FRAME_TOP,FRAME_WIDTH,FRAME_HEIGHT)
            GL.glDisable(GL.GL_DEPTH_TEST);GL.glDisable(GL.GL_CULL_FACE);GL.glEnable(GL.GL_BLEND);GL.glBlendFunc(GL.GL_SRC_ALPHA,GL.GL_ONE_MINUS_SRC_ALPHA)
            val sampleCount=IntArray(1);GL.glGetIntegerv(GL.GL_SAMPLES,sampleCount,0);samples=sampleCount[0]
            // Names from a lost GL context are invalid; onSurfaceChanged allocates anew.
            framebuffer=0;texture=0
            if(samples==0 && smoothingEnabled)edgeProgram=createEdgeProgram()
            gpuInfo=context.getString(R.string.renderer_info,GL.glGetString(GL.GL_RENDERER),if(samples>0)context.getString(R.string.aa_msaa,samples) else context.getString(if(smoothingEnabled)R.string.aa_fxaa else R.string.aa_off))
            android.util.Log.i("BoomRenderer",gpuInfo);fps.reset()
        }
        override fun onSurfaceChanged(gl:GL10?,w:Int,h:Int){
            width=w;height=h
            val scale=minOf(w/FRAME_WIDTH,h/FRAME_HEIGHT)
            viewportW=(FRAME_WIDTH*scale).toInt();viewportH=(FRAME_HEIGHT*scale).toInt()
            viewportX=(w-viewportW)/2;viewportY=(h-viewportH)/2
            if(samples==0 && smoothingEnabled)allocateEdgeBuffer()
            android.util.Log.i("BoomRenderer","Surface ${w}×${h}; $gpuInfo")
        }
        private fun createEdgeProgram():Int {
            val range=IntArray(2);val precision=IntArray(1)
            GL.glGetShaderPrecisionFormat(GL.GL_FRAGMENT_SHADER,GL.GL_HIGH_FLOAT,range,0,precision,0)
            val uvPrecision=if(precision[0]>0)"highp" else "mediump"
            val vertex=shader(GL.GL_VERTEX_SHADER,"attribute vec2 p;varying $uvPrecision vec2 uv;void main(){uv=p*0.5+0.5;gl_Position=vec4(p,0.0,1.0);}")
            val fragment=shader(GL.GL_FRAGMENT_SHADER,"""
                #ifdef GL_FRAGMENT_PRECISION_HIGH
                precision highp float;
                #else
                precision mediump float;
                #endif
                varying $uvPrecision vec2 uv;uniform sampler2D image;uniform vec2 pixel;
                float luminance(vec3 c){return dot(c,vec3(0.299,0.587,0.114));}
                void main(){
                    vec3 m=texture2D(image,uv).rgb;
                    float a=luminance(texture2D(image,uv+vec2(-1.0,-1.0)*pixel).rgb);
                    float b=luminance(texture2D(image,uv+vec2(1.0,-1.0)*pixel).rgb);
                    float c=luminance(texture2D(image,uv+vec2(-1.0,1.0)*pixel).rgb);
                    float d=luminance(texture2D(image,uv+vec2(1.0,1.0)*pixel).rgb);
                    float lm=luminance(m),lo=min(lm,min(min(a,b),min(c,d))),hi=max(lm,max(max(a,b),max(c,d)));
                    if(hi-lo<max(0.025,hi*0.125)){gl_FragColor=vec4(m,1.0);return;}
                    vec2 direction=vec2(-((a+b)-(c+d)),(a+c)-(b+d));
                    float reduction=max((a+b+c+d)*0.03125,0.0078125);
                    direction=clamp(direction/(min(abs(direction.x),abs(direction.y))+reduction),vec2(-8.0),vec2(8.0))*pixel;
                    vec3 inner=0.5*(texture2D(image,uv-direction/6.0).rgb+texture2D(image,uv+direction/6.0).rgb);
                    vec3 outer=inner*0.5+0.25*(texture2D(image,uv-direction*0.5).rgb+texture2D(image,uv+direction*0.5).rgb);
                    float l=luminance(outer);
                    gl_FragColor=vec4(l<lo||l>hi?inner:outer,1.0);
                }
            """.trimIndent())
            val id=GL.glCreateProgram();GL.glAttachShader(id,vertex);GL.glAttachShader(id,fragment);GL.glLinkProgram(id)
            val ok=IntArray(1);GL.glGetProgramiv(id,GL.GL_LINK_STATUS,ok,0);check(ok[0]!=0){GL.glGetProgramInfoLog(id)}
            GL.glDeleteShader(vertex);GL.glDeleteShader(fragment);return id
        }
        private fun allocateEdgeBuffer(){
            if(texture!=0)GL.glDeleteTextures(1,intArrayOf(texture),0)
            if(framebuffer!=0)GL.glDeleteFramebuffers(1,intArrayOf(framebuffer),0)
            val ids=IntArray(1);GL.glGenTextures(1,ids,0);texture=ids[0]
            GL.glBindTexture(GL.GL_TEXTURE_2D,texture)
            GL.glTexParameteri(GL.GL_TEXTURE_2D,GL.GL_TEXTURE_MIN_FILTER,GL.GL_LINEAR)
            GL.glTexParameteri(GL.GL_TEXTURE_2D,GL.GL_TEXTURE_MAG_FILTER,GL.GL_LINEAR)
            GL.glTexParameteri(GL.GL_TEXTURE_2D,GL.GL_TEXTURE_WRAP_S,GL.GL_CLAMP_TO_EDGE)
            GL.glTexParameteri(GL.GL_TEXTURE_2D,GL.GL_TEXTURE_WRAP_T,GL.GL_CLAMP_TO_EDGE)
            GL.glTexImage2D(GL.GL_TEXTURE_2D,0,GL.GL_RGBA,width,height,0,GL.GL_RGBA,GL.GL_UNSIGNED_BYTE,null)
            GL.glGenFramebuffers(1,ids,0);framebuffer=ids[0]
            GL.glBindFramebuffer(GL.GL_FRAMEBUFFER,framebuffer)
            GL.glFramebufferTexture2D(GL.GL_FRAMEBUFFER,GL.GL_COLOR_ATTACHMENT0,GL.GL_TEXTURE_2D,texture,0)
            if(GL.glCheckFramebufferStatus(GL.GL_FRAMEBUFFER)!=GL.GL_FRAMEBUFFER_COMPLETE){
                android.util.Log.w("BoomRenderer","Edge buffer unavailable, rendering directly")
                GL.glDeleteFramebuffers(1,intArrayOf(framebuffer),0);framebuffer=0
                GL.glDeleteTextures(1,intArrayOf(texture),0);texture=0
                gpuInfo=context.getString(R.string.renderer_info,GL.glGetString(GL.GL_RENDERER),context.getString(R.string.aa_unavailable))
            }
            GL.glBindFramebuffer(GL.GL_FRAMEBUFFER,0)
        }
        private fun resolveEdges(){
            GL.glBindFramebuffer(GL.GL_FRAMEBUFFER,0);GL.glViewport(0,0,width,height)
            GL.glDisableVertexAttribArray(pos);GL.glDisableVertexAttribArray(color)
            GL.glDisable(GL.GL_BLEND);GL.glUseProgram(edgeProgram)
            GL.glActiveTexture(GL.GL_TEXTURE0);GL.glBindTexture(GL.GL_TEXTURE_2D,texture)
            GL.glUniform1i(GL.glGetUniformLocation(edgeProgram,"image"),0)
            GL.glUniform2f(GL.glGetUniformLocation(edgeProgram,"pixel"),1f/width,1f/height)
            val attr=GL.glGetAttribLocation(edgeProgram,"p");screen.position(0)
            GL.glEnableVertexAttribArray(attr);GL.glVertexAttribPointer(attr,2,GL.GL_FLOAT,false,8,screen)
            GL.glDrawArrays(GL.GL_TRIANGLE_STRIP,0,4);GL.glDisableVertexAttribArray(attr)
            GL.glEnable(GL.GL_BLEND)
        }
        override fun onDrawFrame(gl:GL10?){
            if(handle==0L)return
            val now=System.nanoTime();val dt=fps.tick(now)
            feed.copyInto(packet);config.copyInto(packet,1092)
            if(lastTitle!=title || lastCaption!=caption){lastTitle=title;lastCaption=caption;RustBridge.text(handle,lastTitle,lastCaption)}
            if(now-volumeTime>500_000_000L){volume=audio.getStreamVolume(AudioManager.STREAM_MUSIC);maxVolume=audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC);volumeTime=now}
            packet[1105]=volume.toFloat();packet[1106]=maxVolume.toFloat()
            val count=RustBridge.frame(handle,packet,dt)
            GL.glBindFramebuffer(GL.GL_FRAMEBUFFER,framebuffer);GL.glViewport(viewportX,viewportY,viewportW,viewportH)
            GL.glClearColor(0f,0f,0f,1f);GL.glClear(GL.GL_COLOR_BUFFER_BIT);GL.glUseProgram(program)
            vertices.position(0);GL.glEnableVertexAttribArray(pos);GL.glVertexAttribPointer(pos,2,GL.GL_FLOAT,false,24,vertices)
            vertices.position(2);GL.glEnableVertexAttribArray(color);GL.glVertexAttribPointer(color,4,GL.GL_FLOAT,false,24,vertices)
            GL.glDrawArrays(GL.GL_TRIANGLES,0,count)
            if(framebuffer!=0)resolveEdges()
        }
        fun dispose(){if(handle!=0L){RustBridge.destroy(handle);handle=0}}
    }
    /** Prefer the smallest available multisample buffer, with an ordinary ES2 fallback.
     * No extra full-screen framebuffer or supersampling pass on older head units. */
    private class SmoothConfigChooser(private val enabled:Boolean):EGLConfigChooser {
        override fun chooseConfig(egl:EGL10,display:EGLDisplay):EGLConfig {
            for (multisample in if(enabled)listOf(true,false) else listOf(false)) {
                val attrs=intArrayOf(EGL10.EGL_RED_SIZE,8,EGL10.EGL_GREEN_SIZE,8,
                    EGL10.EGL_BLUE_SIZE,8,EGL10.EGL_ALPHA_SIZE,8,
                    EGL10.EGL_DEPTH_SIZE,0,EGL10.EGL_STENCIL_SIZE,0,
                    0x3040,4,EGL10.EGL_SURFACE_TYPE,EGL10.EGL_WINDOW_BIT,
                    EGL10.EGL_SAMPLE_BUFFERS,if(multisample)1 else 0,
                    EGL10.EGL_SAMPLES,if(multisample)2 else 0,EGL10.EGL_NONE)
                val count=IntArray(1)
                if(!egl.eglChooseConfig(display,attrs,null,0,count) || count[0]==0)continue
                val configs=arrayOfNulls<EGLConfig>(count[0])
                if(!egl.eglChooseConfig(display,attrs,configs,configs.size,count))continue
                fun value(config:EGLConfig,attribute:Int):Int {
                    val result=IntArray(1);egl.eglGetConfigAttrib(display,config,attribute,result);return result[0]
                }
                return configs.filterNotNull().minByOrNull {
                    value(it,EGL10.EGL_SAMPLES)*100+value(it,EGL10.EGL_DEPTH_SIZE)+value(it,EGL10.EGL_STENCIL_SIZE)
                } ?: continue
            }
            error("No compatible RGBA OpenGL ES 2 window configuration")
        }
    }
    companion object {
        // Fixed framing of the existing design. Uniform fitting, no responsive reflow.
        // 1092 audio values + 19 settings; must match boom_core::FRAME_PACKET_LEN.
        private const val FRAME_PACKET_LEN=1111
        private const val FRAME_LEFT=72f
        private const val FRAME_TOP=58f
        private const val FRAME_WIDTH=1108f
        private const val FRAME_HEIGHT=624f
        fun defaultConfig()=floatArrayOf(2f,0f,20f,160f,0f,35f,160f,1.8f,1.5f,250f,0f,4f,0f,0f,15f,2f,0f,0f,0f)}
}
