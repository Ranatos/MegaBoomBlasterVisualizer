package com.megaboomblaster.visualizer

import android.Manifest
import android.app.Activity
import android.app.AlertDialog
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.view.Gravity
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.widget.*
import com.megaboomblaster.visualizer.render.LiveAudioFeed
import com.megaboomblaster.visualizer.render.RustVisualizerView

class MainActivity:Activity(){
    private lateinit var feed:LiveAudioFeed
    private lateinit var display:RustVisualizerView
    private val prefs by lazy {getSharedPreferences("boom_rust_settings",Context.MODE_PRIVATE)}
    private var config=RustVisualizerView.defaultConfig()
    private var active=false
    private var askingPermission=false

    override fun onCreate(savedInstanceState:Bundle?){
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        for(i in config.indices)config[i]=prefs.getFloat("value_$i",config[i])
        // Migrate the removed waveform choice to the continuous bass sine mode.
        config[4]=config[4].toInt().coerceIn(0,1).toFloat()
        feed=LiveAudioFeed(this)
        val root=FrameLayout(this).apply{setBackgroundColor(Color.BLACK)}
        display=RustVisualizerView(this,feed,prefs.getBoolean("edge_aa",true))
        display.config=config.copyOf();display.targetFps=prefs.getInt("fps",60)
        display.title=prefs.getString("title",getString(R.string.default_title))?:getString(R.string.default_title)
        display.caption=prefs.getString("caption",getString(R.string.default_caption))?:getString(R.string.default_caption)
        root.addView(display,FrameLayout.LayoutParams(-1,-1))
        val menu=View(this).apply{
            isClickable=true;isFocusable=true
            importantForAccessibility=View.IMPORTANT_FOR_ACCESSIBILITY_YES
            contentDescription=getString(R.string.menu_description)
            setOnClickListener{showSettings()}
        }
        root.addView(menu,FrameLayout.LayoutParams(dp(64),dp(64),Gravity.TOP or Gravity.END))
        root.setOnApplyWindowInsetsListener { _,insets ->
            val safe=if(Build.VERSION.SDK_INT>=30){
                val b=insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
                intArrayOf(b.left,b.top,b.right,b.bottom)
            }else{
                @Suppress("DEPRECATION")
                val flags=window.decorView.systemUiVisibility
                val navHidden=flags and View.SYSTEM_UI_FLAG_HIDE_NAVIGATION!=0
                val statusHidden=flags and View.SYSTEM_UI_FLAG_FULLSCREEN!=0
                val b=intArrayOf(
                    if(navHidden)0 else insets.systemWindowInsetLeft,
                    if(statusHidden)0 else insets.systemWindowInsetTop,
                    if(navHidden)0 else insets.systemWindowInsetRight,
                    if(navHidden)0 else insets.systemWindowInsetBottom)
                if(Build.VERSION.SDK_INT>=28)insets.displayCutout?.let{c->
                    b[0]=maxOf(b[0],c.safeInsetLeft);b[1]=maxOf(b[1],c.safeInsetTop)
                    b[2]=maxOf(b[2],c.safeInsetRight);b[3]=maxOf(b[3],c.safeInsetBottom)
                }
                b
            }
            val gap=dp(8)
            margins(display,safe[0]+gap,safe[1]+gap,safe[2]+gap,safe[3]+gap)
            // Invisible hit area reaches the safe corner; no extra gap to miss with a tap.
            margins(menu,0,safe[1],safe[2],0)
            insets
        }
        margins(display,dp(8),dp(8),dp(8),dp(8))
        setContentView(root);fullscreen();root.requestApplyInsets()
    }
    override fun onResume(){super.onResume();active=true;startAudio();display.onResume();fullscreen()}
    override fun onPause(){active=false;display.onPause();feed.stop();super.onPause()}
    override fun onWindowFocusChanged(focus:Boolean){super.onWindowFocusChanged(focus);if(focus)fullscreen()}
    private fun startAudio(){
        feed.stop()
        if(config[12]>0.5f)return
        if(checkSelfPermission(Manifest.permission.RECORD_AUDIO)==PackageManager.PERMISSION_GRANTED)feed.start()
        else if(!askingPermission){askingPermission=true;requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO),23)}
    }
    override fun onRequestPermissionsResult(code:Int,permissions:Array<out String>,results:IntArray){
        super.onRequestPermissionsResult(code,permissions,results)
        if(code==23){askingPermission=false;if(results.firstOrNull()==PackageManager.PERMISSION_GRANTED){if(active)startAudio()}else Toast.makeText(this,R.string.permission_denied,Toast.LENGTH_LONG).show()}
    }

    private fun showSettings(){
        val panel=LinearLayout(this).apply{orientation=LinearLayout.VERTICAL;setPadding(dp(20),dp(8),dp(20),dp(16))}
        val pending=config.copyOf()
        fun label(text:String)=TextView(this).also{it.text=text;it.textSize=14f;it.setPadding(0,dp(14),0,dp(4));panel.addView(it)}
        fun choice(title:Int,options:Int,selected:Int,change:(Int)->Unit):Spinner{
            label(getString(title))
            return Spinner(this).also{spinner->
                spinner.adapter=ArrayAdapter(this,android.R.layout.simple_spinner_dropdown_item,resources.getStringArray(options))
                spinner.setSelection(selected);panel.addView(spinner)
                spinner.onItemSelectedListener=object:AdapterView.OnItemSelectedListener{
                    override fun onNothingSelected(parent:AdapterView<*>?){}
                    override fun onItemSelected(parent:AdapterView<*>?,view:View?,position:Int,id:Long){change(position)}
                }
            }
        }
        fun slider(title:Int,index:Int,min:Int,max:Int,step:Float=1f,unit:Int){
            val text=label("")
            fun value(v:Float)=if(step<1)String.format(uiLocale(),"%.1f",v) else v.toInt().toString()
            text.text=getString(R.string.setting_value,getString(title),value(pending[index]),getString(unit))
            val bar=SeekBar(this);bar.max=max-min;bar.progress=(pending[index]/step).toInt()-min;panel.addView(bar)
            bar.setOnSeekBarChangeListener(object:SeekBar.OnSeekBarChangeListener{
                override fun onStartTrackingTouch(s:SeekBar?){}
                override fun onStopTrackingTouch(s:SeekBar?){}
                override fun onProgressChanged(s:SeekBar?,p:Int,user:Boolean){if(user){pending[index]=(p+min)*step;text.text=getString(R.string.setting_value,getString(title),value(pending[index]),getString(unit))}}
            })
        }
        choice(R.string.audio_source,R.array.audio_source_options,if(config[12]>.5f)1 else 0){pending[12]=it.toFloat()}
        slider(R.string.sensitivity,16,-12,24,unit=R.string.unit_db)
        slider(R.string.band_balance,17,0,100,unit=R.string.unit_percent)
        label(getString(R.string.balance_help))
        choice(R.string.band_layout,R.array.layout_options,config[0].toInt()){pending[0]=it.toFloat()}
        choice(R.string.smoothing,R.array.smoothing_options,config[1].toInt()){pending[1]=it.toFloat()}
        slider(R.string.attack,2,5,100,unit=R.string.unit_ms)
        slider(R.string.release,3,20,500,unit=R.string.unit_ms)
        label(getString(R.string.master_display))
        label(getString(R.string.master_help))
        slider(R.string.master_gain,18,-12,12,unit=R.string.unit_db)
        choice(R.string.lower_display,R.array.lower_options,config[4].toInt()){pending[4]=it.toFloat()}
        slider(R.string.bass_from,5,20,150,unit=R.string.unit_hz)
        slider(R.string.bass_to,6,80,300,unit=R.string.unit_hz)
        slider(R.string.bass_gain,7,5,40,.1f,R.string.unit_factor)
        slider(R.string.kick_threshold,8,11,30,.1f,R.string.unit_factor)
        slider(R.string.kick_decay,9,100,600,unit=R.string.unit_ms)
        slider(R.string.ring_speed,11,10,80,.1f,R.string.unit_hz)
        val depth=Switch(this).apply{setText(R.string.depth_weight);isChecked=config[10]>.5f};panel.addView(depth)
        val rate=choice(R.string.frame_rate,R.array.frame_rate_options,if(display.targetFps==30)1 else 0){}
        val antialias=Switch(this).apply{setText(R.string.antialiasing);isChecked=prefs.getBoolean("edge_aa",true)};panel.addView(antialias)
        choice(R.string.volume_display,R.array.volume_options,config[15].toInt()){pending[15]=it.toFloat()}
        label(getString(R.string.upper_caption))
        val titleText=EditText(this).apply{setText(this@MainActivity.display.title);isSingleLine=true;filters=arrayOf(android.text.InputFilter.LengthFilter(32));setSelectAllOnFocus(true)};panel.addView(titleText)
        label(getString(R.string.lower_caption))
        val captionText=EditText(this).apply{setText(this@MainActivity.display.caption);isSingleLine=true;filters=arrayOf(android.text.InputFilter.LengthFilter(40));setSelectAllOnFocus(true)};panel.addView(captionText)
        label(getString(R.string.settings_details,getString(R.string.live_help),if(config[12]>.5f)getString(R.string.source_demo) else feed.label,display.gpuInfo))
        val scroll=ScrollView(this).apply{addView(panel)}
        AlertDialog.Builder(this).setTitle(getString(R.string.settings_title,getString(R.string.app_name))).setView(scroll)
            .setPositiveButton(R.string.apply){_,_->
                pending[6]=maxOf(pending[6],pending[5]+20);pending[10]=if(depth.isChecked)1f else 0f
                config=pending;display.config=config.copyOf();display.title=titleText.text.toString();display.caption=captionText.text.toString();display.targetFps=if(rate.selectedItemPosition==1)30 else 60
                val aaChanged=antialias.isChecked!=prefs.getBoolean("edge_aa",true)
                val editor=prefs.edit().putBoolean("edge_aa",antialias.isChecked);for(i in config.indices)editor.putFloat("value_$i",config[i]);editor.putInt("fps",display.targetFps).putString("title",display.title).putString("caption",display.caption).apply()
                if(aaChanged)recreate() else {if(active)startAudio()}
            }.setNegativeButton(R.string.cancel,null).show()
    }
    @Suppress("DEPRECATION")
    private fun uiLocale():java.util.Locale=if(Build.VERSION.SDK_INT>=24)resources.configuration.locales[0] else resources.configuration.locale
    private fun margins(view:View,left:Int,top:Int,right:Int,bottom:Int){
        val p=view.layoutParams as FrameLayout.LayoutParams
        if(p.leftMargin!=left || p.topMargin!=top || p.rightMargin!=right || p.bottomMargin!=bottom){
            p.setMargins(left,top,right,bottom);view.layoutParams=p
        }
    }
    private fun dp(v:Int)=(v*resources.displayMetrics.density).toInt()
    @Suppress("DEPRECATION")
    private fun fullscreen(){
        if(Build.VERSION.SDK_INT>=30){window.setDecorFitsSystemWindows(false);window.insetsController?.let{it.hide(WindowInsets.Type.statusBars() or WindowInsets.Type.navigationBars());it.systemBarsBehavior=WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE}}
        else {window.decorView.systemUiVisibility=View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY or View.SYSTEM_UI_FLAG_FULLSCREEN or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or View.SYSTEM_UI_FLAG_LAYOUT_STABLE or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION}
    }
}
