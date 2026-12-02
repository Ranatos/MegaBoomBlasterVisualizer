"""Build-only: pip install fonttools mapbox-earcut numpy; no runtime dependencies.
Convert unmodified Tomorrow SemiBold outlines/metrics into a portable triangle font.
"""
from pathlib import Path
import json, math
import numpy as np
import mapbox_earcut as earcut
from fontTools.ttLib import TTFont
from fontTools.pens.basePen import BasePen
base=Path(__file__).resolve().parent
font=TTFont(base/'fonts/Tomorrow-SemiBold.ttf')
glyphset=font.getGlyphSet();cmap=font.getBestCmap();cap=font['OS/2'].sCapHeight;factor=8/cap
chars=sorted(set(chr(i) for i in range(32,127))|set('ÄÖÜäöüß€'))
chars=[c for c in chars if ord(c) in cmap]
class Outline(BasePen):
 def __init__(self):super().__init__(glyphset);self.rings=[];self.points=[]
 def _moveTo(self,p):self.points=[p]
 def _lineTo(self,p):self.points.append(p)
 def _qCurveToOne(self,b,c):
  a=self._getCurrentPoint();steps=max(2,math.ceil((math.dist(a,b)+math.dist(b,c))/20))
  for i in range(1,steps+1):
   t=i/steps;self.points.append(tuple((1-t)**2*a[k]+2*(1-t)*t*b[k]+t*t*c[k] for k in range(2)))
 def _curveToOne(self,b,c,d):
  a=self._getCurrentPoint();steps=max(3,math.ceil((math.dist(a,b)+math.dist(b,c)+math.dist(c,d))/20))
  for i in range(1,steps+1):
   t=i/steps;self.points.append(tuple((1-t)**3*a[k]+3*(1-t)**2*t*b[k]+3*(1-t)*t*t*c[k]+t**3*d[k] for k in range(2)))
 def _closePath(self):
  if len(self.points)>1 and self.points[0]==self.points[-1]:self.points.pop()
  if len(self.points)>=3:self.rings.append(self.points)
  self.points=[]
 def _endPath(self):self._closePath()
def inside(p,ring):
 x,y=p;result=False
 for a,b in zip(ring,ring[1:]+ring[:1]):
  if (a[1]>y)!=(b[1]>y) and x<(b[0]-a[0])*(y-a[1])/(b[1]-a[1])+a[0]:result=not result
 return result
def literal(c):return "'\\''" if c=="'" else "'\\\\'" if c=='\\' else repr(c)
out=['// Generated from Tomorrow SemiBold by the Tomorrow Project Authors. SIL OFL 1.1; see fonts/OFL.txt.',"pub fn glyph(ch:char)-> &'static [[f32;2]] {match ch {"]
for ch in chars:
 pen=Outline();glyphset[cmap[ord(ch)]].draw(pen);rings=pen.rings
 depths=[sum(inside(r[0],other) for j,other in enumerate(rings) if j!=i) for i,r in enumerate(rings)]
 tris=[]
 for i,ring in enumerate(rings):
  if depths[i]%2:continue
  group=[ring]+[r for j,r in enumerate(rings) if depths[j]==depths[i]+1 and inside(r[0],ring)]
  coords=np.array([p for r in group for p in r],dtype=np.float64)
  ends=np.cumsum([len(r) for r in group],dtype=np.uint32)
  indices=earcut.triangulate_float64(coords,ends)
  for index in indices:
   x,y=coords[index];tris.append([x*factor,(cap-y)*factor])
 out.append(literal(ch)+' => &['+','.join('['+','.join(f'{v:.5f}' for v in p)+']' for p in tris)+'],')
out.append("_=>glyph('?'),}}")
out.append('pub fn advance(ch:char)->f32 {match ch {')
for ch in chars:out.append(f"{literal(ch)} => {font['hmtx'][cmap[ord(ch)]][0]*factor:.5f},")
out.append("_=>advance('?'),}}")
# Horizontal pair positioning, including class-based GPOS tables.
pairs={}
if 'GPOS' in font:
 for lookup in font['GPOS'].table.LookupList.Lookup:
  if lookup.LookupType!=2:continue
  for table in lookup.SubTable:
   for left in chars:
    lname=cmap[ord(left)]
    if lname not in table.Coverage.glyphs:continue
    for right in chars:
     rname=cmap[ord(right)];value=None
     if table.Format==1:
      pairset=table.PairSet[table.Coverage.glyphs.index(lname)]
      value=next((r.Value1 for r in pairset.PairValueRecord if r.SecondGlyph==rname),None)
     elif table.Format==2:
      c1=table.ClassDef1.classDefs.get(lname,0);c2=table.ClassDef2.classDefs.get(rname,0)
      value=table.Class1Record[c1].Class2Record[c2].Value1
     amount=getattr(value,'XAdvance',0) or 0
     if amount:pairs[left,right]=pairs.get((left,right),0)+amount*factor
out.append('pub fn kerning(left:char,right:char)->f32 {match (left,right) {')
for (left,right),amount in pairs.items():out.append(f'({literal(left)},{literal(right)})=>{amount:.5f},')
out.append('_=>0.,}}')
out.append('pub fn measure(text:&str)->f32 {let mut width=0.;let mut previous=None;for ch in text.chars(){if let Some(left)=previous{width+=kerning(left,ch);}width+=advance(ch);previous=Some(ch);}width}')
(base/'src/font.rs').write_text('\n'.join(out)+'\n')
print('Generated',len(chars),'complete font glyphs and',len(pairs),'kerning pairs')
