// Offline vegetation pass. All coordinates in the output are track-local.
import * as T from '../outputs/vendor/three.module.js';
import {createRoadMask} from '../outputs/track-scenery.mjs';
import {landscapeRadius,roadDistance} from '../outputs/world-terrain.mjs';

// RG8 at 2 m/texel. Red is canopy occlusion, green encodes verges (+) or paving (-) around a midpoint of 128.
// Unlike a vertex tint this also resolves a verge on a 32 m SRTM mesh.
export function coverMap(track, origin, data, plants, buildings, id) {
  const ppm = track.pixelsPerMeter || 1;
  const padding = data ? landscapeRadius(data)+16 : 180;
  const width = Math.ceil(track.bounds.width/ppm/2+padding);
  const height = Math.ceil(track.bounds.height/ppm/2+padding);
  const pixels = Buffer.alloc(8+2*width*height);
  pixels.writeUInt32LE(width,0);
  pixels.writeUInt32LE(height,4);
  for(let i=9;i<pixels.length;i+=2) pixels[i]=128;
  function paint(x,y,r,channel,strength) {
    const u=(x-origin.x)/ppm*.5+width*.5-.5, v=(y-origin.y)/ppm*.5+height*.5-.5;
    const radius=r*.5;
    for(let j=Math.max(0,Math.ceil(v-radius));j<=Math.min(height-1,v+radius);j++){
      for(let i=Math.max(0,Math.ceil(u-radius));i<=Math.min(width-1,u+radius);i++){
        const a=Math.max(0,1-((u-i)**2+(v-j)**2)/(radius*radius));
        const k=8+2*(j*width+i)+channel;
        const val=Math.round(strength*a*a);
        if(channel===0) pixels[k]=Math.max(pixels[k],val);
        else if(val<0) pixels[k]=Math.min(pixels[k],128+val);
        else if(val>0) pixels[k]=Math.max(pixels[k],128+val);
      }
    }
  }
  for(const p of plants){
    const r=p.radius/ppm;
    paint(p.x,p.y,r*1.6+1,0,234);
    if (!p.bush) paint(p.x+p.height*.28,p.y-p.height*.32,r*1.8,0,158);
  }
  // Sample facade edges, following the original footprints on sloping land.
  // Reserve the opposite half of the same channel for the racing surface.
  function line(a,b,radius,strength){
    const steps=Math.max(1,Math.ceil(Math.hypot(b.x-a.x,b.y-a.y)/ppm));
    for(let j=0;j<steps;j++) paint(a.x+(b.x-a.x)*j/steps,a.y+(b.y-a.y)*j/steps,radius,1,strength);
  }
  for(const {corners} of buildings){
    corners.forEach((a,i)=>line(a,corners[(i+1)%corners.length],id==='monaco'?9:5,-128));
  }
  for(const {a,b} of track.walls){
    line(a,b,16,127);
  }
  return pixels;
}

export function plantScene(track,origin,terrain,scenery,plan,id,place) {
  const ppm=track.pixelsPerMeter || 1;
  const {heightAt,waterAt}=terrain.userData;
  const mask=createRoadMask(track);
  const distanceAt=terrain.userData.distanceAt || roadDistance(track);
  let seed=38127;
  function random() {
    seed=(Math.imul(seed,1664525)+1013904223)>>>0;
    return seed/4294967296;
  }
  const plants=[], grass=new Map();
  // Cluster actual tapered blades. Small tiles can be culled by the camera.
  function tuft(x,y,h) {
    const key=Math.floor(x/ppm/50)+','+Math.floor(y/ppm/50);
    if(!grass.has(key)) grass.set(key,{vertices:[],colors:[]});
    const {vertices,colors}=grass.get(key);
    const ox=x-origin.x,oz=y-origin.y,base=heightAt(x,y)-.165;
    const shade=.55+random()*.66;
    const straw=random()<.17;
    const tint=straw?[.34,.27,.088]:[.105,.18,.036];
    for(let j=0;j<6;j++){
      const angle=random()*6.283,dx=Math.sin(angle),dz=Math.cos(angle);
      const s=h*(.51+random()*.68),w=.076*s;
      const a=ox+dx*s*.31,b=oz+dz*s*.31;
      vertices.push(a+dz*w,base,b-dx*w,a-dz*w,base,b+dx*w,a+dx*s*.42,base+s,b+dz*s*.42);
      for(const light of [.36,.44,1.35]) for(const c of tint) colors.push(c*light*shade);
    }
  }
  const palette=id==='le-mans'?[0,1,2,3,4,5,6]:[0,0,2,3,4,4,5,5,6];
  for(const p of plan.plants) {
    const {x,y,radius:r}=p;
    const wet=(x,y)=>waterAt && waterAt(x,y)>.25;
    if(mask(x,y) || wet(x,y) || wet(x+r,y) || wet(x-r,y) || wet(x,y+r) || wet(x,y-r)) continue;
    // Ground layer is lowered 13 cm by the Rust renderer. Sink trunk bases
    // slightly into the slope to avoid a strip of light beneath them.
    const tree={...p,groundY:heightAt(x,y)-.24};
    const distance=distanceAt(x,y);
    if(distance*ppm<Math.SQRT2*r+.7*ppm) continue;
    if(p.bush) {
      // Bury the stem so only the textured lower canopy is exposed.
      const size=Math.min(p.height/.52,2.95*r);
      place('tree',Math.floor(random()*2),{...tree,groundY:tree.groundY-size*.48},size,true);
    } else if(distance<165 && random()<(p.woodland ? .18 : .48)){
      place('tree',Math.floor(random()*2),tree);
    } else if(distance>360 && random()<.025){
      place('oak',0,tree);
    } else {
      // Keep distant stands inexpensive with crossed, alpha-tested foliage.
      tree.groundY-=p.height*.035;
      place('european',palette[Math.floor(random()*palette.length)],tree);
    }
    plants.push(p);
    if(!p.woodland) {
      const n=p.bush?12:5;
      for(let i=0;i<n;i++){
        const a=random()*6.283,d=r*(.48+random()*.31);
        const u=x+Math.cos(a)*d,v=y+Math.sin(a)*d;
        if(!wet(u,v) && !mask(u,v)) tuft(u,v,(.22+random()*.36)*ppm);
      }
    }
  }
  // Patchy taller growth near fences. Keep the paved runoff zones clear.
  if(id!=='monaco'){
    const {footprint,zones}=scenery.plan;
    for(let i=0;i<footprint.length;i+=2){
      const a=footprint[i],b=footprint[i+1];
      if(!b || random()<.31 || zones.some(z=>Math.hypot(a.x-z.point.x,a.y-z.point.y)<
         (Math.max(z.before,z.after)+z.width+10)*ppm)) continue;
      for(let j=0;j<12;j++){
        const t=random(),x=a.x+(b.x-a.x)*t+(random()-.5)*ppm,y=a.y+(b.y-a.y)*t+(random()-.5)*ppm;
        if(!mask(x,y) && (!waterAt || waterAt(x,y)<.25) &&
           distanceAt(x,y)>2)
          tuft(x,y,(.19+random()*.23)*ppm);
      }
    }
  }
  const group=new T.Group();
  const grassMat=new T.MeshLambertMaterial({vertexColors:true});
  for(const {vertices,colors} of grass.values()){
    const geometry=new T.BufferGeometry();
    geometry.setAttribute('position',new T.Float32BufferAttribute(vertices,3));
    geometry.setAttribute('color',new T.Float32BufferAttribute(colors,3));
    // Upward blade normals keep both sides softly lit.
    const normals=new Float32Array(vertices.length);
    for(let i=1;i<normals.length;i+=3) normals[i]=1;
    geometry.setAttribute('normal',new T.BufferAttribute(normals,3));
    group.add(new T.Mesh(geometry,grassMat));
  }
  return {plants,group};
}
