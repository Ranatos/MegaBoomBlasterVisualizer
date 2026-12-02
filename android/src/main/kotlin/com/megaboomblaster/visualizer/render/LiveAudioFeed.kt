package com.megaboomblaster.visualizer.render

import android.Manifest
import android.content.*
import android.content.pm.PackageManager
import android.media.audiofx.AudioEffect
import android.media.audiofx.Visualizer
import android.os.Build
import com.megaboomblaster.visualizer.R

/** Android-only adapter. FFT interpretation, bands and animation are in Rust. */
class LiveAudioFeed(private val context: Context) {
    private val lock=Any()
    private val data=FloatArray(1092)
    private var effect: Visualizer?=null
    private var lastFft=0L
    private var registered=false
    @Volatile private var labelId=R.string.audio_no_signal
    val label:String get()=context.getString(labelId)
    private val receiver=object: BroadcastReceiver(){
        override fun onReceive(c:Context?,intent:Intent?){
            if(effect==null && intent?.action==AudioEffect.ACTION_OPEN_AUDIO_EFFECT_CONTROL_SESSION){
                val session=intent.getIntExtra(AudioEffect.EXTRA_AUDIO_SESSION,0)
                if(session>0)attach(session)
            }
        }
    }
    fun start(){
        if(context.checkSelfPermission(Manifest.permission.RECORD_AUDIO)!=PackageManager.PERMISSION_GRANTED){labelId=R.string.audio_permission_required;return}
        if(!attach(0))labelId=R.string.audio_waiting
        if(!registered){
            val filter=IntentFilter(AudioEffect.ACTION_OPEN_AUDIO_EFFECT_CONTROL_SESSION)
            if(Build.VERSION.SDK_INT>=33)context.registerReceiver(receiver,filter,Context.RECEIVER_EXPORTED)
            else registerLegacy(filter)
            registered=true
        }
    }
    @android.annotation.SuppressLint("UnspecifiedRegisterReceiverFlag")
    private fun registerLegacy(filter:IntentFilter){context.registerReceiver(receiver,filter)}
    private fun attach(session:Int):Boolean {
        try {
            effect?.release();effect=null
            val v=Visualizer(session);effect=v
            val size=1024.coerceIn(Visualizer.getCaptureSizeRange()[0],Visualizer.getCaptureSizeRange()[1])
            v.captureSize=size;v.scalingMode=Visualizer.SCALING_MODE_AS_PLAYED
            synchronized(lock){data.fill(0f);data[1089]=size.toFloat();data[1088]=44100f;lastFft=0}
            v.setDataCaptureListener(object:Visualizer.OnDataCaptureListener {
                override fun onWaveFormDataCapture(v:Visualizer?,wave:ByteArray?,rate:Int){
                    if(wave==null)return
                    synchronized(lock){for(i in 0..63)data[1024+i]=((wave[i*wave.size/64].toInt() and 255)-128)/128f}
                }
                override fun onFftDataCapture(v:Visualizer?,fft:ByteArray?,rate:Int){
                    if(fft==null)return
                    synchronized(lock){
                        for(i in fft.indices)data[i]=fft[i].toFloat()
                        data[1088]=rate/1000f;data[1090]=(data[1090]+1)%1000000f
                        lastFft=System.nanoTime();data[1091]=1f
                    }
                }
            },Visualizer.getMaxCaptureRate(),true,true)
            v.enabled=true;labelId=R.string.audio_live;return true
        }catch(_:RuntimeException){effect?.release();effect=null;return false}
    }
    fun copyInto(packet:FloatArray){synchronized(lock){
        if(System.nanoTime()-lastFft>250_000_000L){data.fill(0f,0,1088);data[1091]=0f}
        System.arraycopy(data,0,packet,0,data.size)
    }}
    fun stop(){
        if(registered){context.unregisterReceiver(receiver);registered=false}
        effect?.release();effect=null
        synchronized(lock){data.fill(0f);lastFft=0}
    }
}
