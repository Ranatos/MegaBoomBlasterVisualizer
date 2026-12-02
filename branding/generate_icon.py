"""Generate Android launcher assets and an editable SVG. Build-only: Pillow."""
from pathlib import Path
from PIL import Image,ImageDraw
root=Path(__file__).resolve().parents[1]
res=root/'android/src/main/res'
background='#080B0B'
cells=[]
for col in range(5):
 for row in range([4,6,7,6,4][col]):
  cells.append((30+col*10,70-row*6,8,4,['#3977DA','#62BE37','#62BE37','#62BE37','#A5C832','#D6B52F','#E68B32'][row]))
# Full 108-unit adaptive foreground, confined to its central safe zone.
def vector(mono=False):
 paths='\n'.join(f'    <path android:fillColor="{"#FFFFFF" if mono else color}" android:pathData="M{x},{y}h{w}v{h}h-{w}z" />' for x,y,w,h,color in cells)
 return f'<vector xmlns:android="http://schemas.android.com/apk/res/android" android:width="108dp" android:height="108dp" android:viewportWidth="108" android:viewportHeight="108">\n{paths}\n</vector>\n'
(res/'drawable/ic_launcher_foreground.xml').write_text(vector())
(res/'drawable/ic_launcher_monochrome.xml').write_text(vector(True))
(res/'drawable/ic_launcher_background.xml').write_text(f'<shape xmlns:android="http://schemas.android.com/apk/res/android" android:shape="rectangle"><solid android:color="{background}" /></shape>\n')
for version in [26,33]:
 directory=res/f'mipmap-anydpi-v{version}';directory.mkdir(exist_ok=True)
 mono='\n    <monochrome android:drawable="@drawable/ic_launcher_monochrome" />' if version==33 else ''
 xml=f'<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">\n    <background android:drawable="@drawable/ic_launcher_background" />\n    <foreground android:drawable="@drawable/ic_launcher_foreground" />{mono}\n</adaptive-icon>\n'
 for name in ['ic_launcher','ic_launcher_round']:(directory/f'{name}.xml').write_text(xml)
brand=root/'branding';brand.mkdir(exist_ok=True)
svg=f'<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 108 108"><title>Mega Boom Blaster Visualizer</title><rect width="108" height="108" rx="22" fill="{background}"/>'
svg+=''.join(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{color}"/>' for x,y,w,h,color in cells)+'</svg>\n'
(brand/'app-icon.svg').write_text(svg)
def raster(size,round_icon=False):
 scale=4;im=Image.new('RGBA',(size*scale,size*scale));d=ImageDraw.Draw(im);s=size*scale/108
 if round_icon:d.ellipse((0,0,size*scale-1,size*scale-1),fill=background)
 else:d.rounded_rectangle((0,0,size*scale-1,size*scale-1),radius=22*s,fill=background)
 for x,y,w,h,color in cells:d.rectangle((round(x*s),round(y*s),round((x+w)*s)-1,round((y+h)*s)-1),fill=color)
 return im.resize((size,size),Image.Resampling.LANCZOS)
raster(1024).save(brand/'app-icon.png')
for density,size in [('mdpi',48),('hdpi',72),('xhdpi',96),('xxhdpi',144),('xxxhdpi',192)]:
 directory=res/f'mipmap-{density}';directory.mkdir(exist_ok=True)
 for old in directory.glob('ic_launcher*.webp'):old.unlink()
 raster(size).save(directory/'ic_launcher.png');raster(size,True).save(directory/'ic_launcher_round.png')
print('Generated SVG, 1024px master, legacy Android PNGs and adaptive vector icons')
