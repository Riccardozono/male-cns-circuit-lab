/* NASA SRTM scenery only. Does not import the solver, policy or save engine. */
import * as T from './vendor/three.module.js';
import {SURFACE_DETAIL_GLSL} from './track-scenery.mjs';
export const WORLD_RADIUS_M=1000;
export const landscapeRadius=data=>data?.entry?.coverageM===2000?2000:WORLD_RADIUS_M;
const contains=(ring,x,y)=>{let inside=false;for(let i=0,j=ring.length-1;i<ring.length;j=i++){const a=ring[i],b=ring[j];if((a[1]>y)!==(b[1]>y)&&x<(b[0]-a[0])*(y-a[1])/(b[1]-a[1])+a[0])inside=!inside;}return inside;};
// Static geographic lookup shared by terrain colours and decorative plants.
// Smaller mapped areas take precedence; water is never filled with trees.
export function createLandCoverIndex(data){
  const cell=160,buckets=new Map(),areas=(data.places.landCover||data.places.greenAreas||[]).map(a=>{
    const bounds=a.polygon.reduce((b,p)=>[Math.min(b[0],p[0]),Math.min(b[1],p[1]),Math.max(b[2],p[0]),Math.max(b[3],p[1])],[Infinity,Infinity,-Infinity,-Infinity]);
    return {...a,bounds,size:(bounds[2]-bounds[0])*(bounds[3]-bounds[1])};
  });
  for(const a of areas)for(let x=Math.floor(a.bounds[0]/cell);x<=Math.floor(a.bounds[2]/cell);x++)for(let y=Math.floor(a.bounds[1]/cell);y<=Math.floor(a.bounds[3]/cell);y++){const key=x+','+y;if(!buckets.has(key))buckets.set(key,[]);buckets.get(key).push(a);}
  for(const list of buckets.values())list.sort((a,b)=>(['water','basin','reservoir'].includes(a.kind)?-1:0)-(['water','basin','reservoir'].includes(b.kind)?-1:0)||a.size-b.size||a.osmWay-b.osmWay);
  return {areas,at(x,y){return (buckets.get(Math.floor(x/cell)+','+Math.floor(y/cell))||[]).find(a=>contains(a.polygon,x,y)&&!(a.holes||[]).some(r=>contains(r,x,y)))||null;}};
}
const clamp=(v,a,b)=>Math.max(a,Math.min(b,v)),smooth=t=>t*t*(3-2*t);
const pending=new Map();
let manifestPromise;
export async function loadLandscape(id){
  if(!['monza','monaco','le-mans'].includes(id))return null;
  if(pending.has(id))return pending.get(id);
  const local=path=>new URL('./data/landscape/'+path,import.meta.url);
  const request=async path=>{const r=await fetch(local(path));if(!r.ok)throw Error('Dati locali non disponibili: '+path);return r;};
  const promise=(async()=>{
    manifestPromise??=request('manifest.json').then(r=>r.json()).catch(e=>{manifestPromise=null;throw e;});
    const manifest=await manifestPromise,entry=manifest.circuits[id];
    if(!entry)throw Error('Circuito senza dati NASA');
    const [bytes,places]=await Promise.all([request(entry.grid.file).then(r=>r.arrayBuffer()),request(entry.placesFile).then(r=>r.json())]);
    if(bytes.byteLength!==entry.grid.columns*entry.grid.rows*4)throw Error('Griglia NASA incompleta');
    const sha=Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256',bytes)),n=>n.toString(16).padStart(2,'0')).join('');
    if(sha!==entry.grid.sha256)throw Error('Integrità griglia NASA non valida');
    const view=new DataView(bytes),heights=Float32Array.from({length:bytes.byteLength/4},(_,i)=>view.getFloat32(i*4,true));
    if(heights.some(h=>!Number.isFinite(h)||h<=-32768))throw Error('Quote NASA non valide');
    return {entry,manifest,heights,places};
  })().catch(error=>{pending.delete(id);throw error;});
  pending.set(id,promise);return promise;
}

// Exact segment BVH: the legacy physics grid is intentionally not reused for
// far-field distance queries, where its early exit is only a local heuristic.
export function roadDistance(track){
  const segments=track.walls.map(w=>({a:w.a,b:w.b,minX:Math.min(w.a.x,w.b.x),maxX:Math.max(w.a.x,w.b.x),minY:Math.min(w.a.y,w.b.y),maxY:Math.max(w.a.y,w.b.y)}));
  function build(list){
    const box={minX:Infinity,maxX:-Infinity,minY:Infinity,maxY:-Infinity};for(const s of list){box.minX=Math.min(box.minX,s.minX);box.maxX=Math.max(box.maxX,s.maxX);box.minY=Math.min(box.minY,s.minY);box.maxY=Math.max(box.maxY,s.maxY);}
    if(list.length<=12)return {...box,list};
    const axis=box.maxX-box.minX>box.maxY-box.minY?'X':'Y';list.sort((a,b)=>(a['min'+axis]+a['max'+axis])-(b['min'+axis]+b['max'+axis]));const m=list.length>>1;return {...box,left:build(list.slice(0,m)),right:build(list.slice(m))};
  }
  const root=build(segments),boxDistance=(b,x,y)=>Math.max(b.minX-x,0,x-b.maxX)**2+Math.max(b.minY-y,0,y-b.maxY)**2;
  return (x,y)=>{
    let best=Infinity;const stack=[root];
    while(stack.length){const node=stack.pop();if(boxDistance(node,x,y)>=best)continue;
      if(node.list){for(const s of node.list){const dx=s.b.x-s.a.x,dy=s.b.y-s.a.y,t=clamp(((x-s.a.x)*dx+(y-s.a.y)*dy)/(dx*dx+dy*dy||1),0,1);best=Math.min(best,(x-s.a.x-dx*t)**2+(y-s.a.y-dy*t)**2);}}
      else{const dl=boxDistance(node.left,x,y),dr=boxDistance(node.right,x,y);if(dl<dr)stack.push(node.right,node.left);else stack.push(node.left,node.right);}
    }
    return Math.sqrt(best)/(track.pixelsPerMeter||1);
  };
}
export function gridHeight(data,x,y){
  const g=data.entry.grid,u=(x-g.origin[0])/g.stepM,v=(y-g.origin[1])/g.stepM;
  if(u<0||v<0||u>g.columns-1||v>g.rows-1)throw Error('Punto esterno alla copertura NASA');
  const ix=Math.min(g.columns-2,Math.floor(u)),iy=Math.min(g.rows-2,Math.floor(v)),fx=u-ix,fy=v-iy,a=iy*g.columns+ix,h=data.heights;
  return h[a]*(1-fx)*(1-fy)+h[a+1]*fx*(1-fy)+h[a+g.columns]*(1-fx)*fy+h[a+g.columns+1]*fx*fy;
}
function extendCoastalBackdrop(geometry,indices,nx,nz,ppm,background){
  const stride=nx+1,perimeter=[];
  for(let x=0;x<nx;x++)perimeter.push(x);
  for(let z=0;z<nz;z++)perimeter.push(z*stride+nx);
  for(let x=nx;x>0;x--)perimeter.push(nz*stride+x);
  for(let z=nz;z>0;z--)perimeter.push(z*stride);

  const start=geometry.attributes.position.count,count=perimeter.length,scales=[1.6,10];
  for(const name of ['position','normal','color','waterMask']){
    const attr=geometry.attributes[name],size=attr.itemSize;
    const values=new Float32Array((start+count*scales.length)*size);
    values.set(attr.array);
    for(const [ring,scale] of scales.entries())for(const [i,vertex] of perimeter.entries()){
      const offset=(start+ring*count+i)*size;
      if(name==='position'){
        const altitude=ring===0?attr.getY(vertex)*.46:-.16*ppm;
        values.set([attr.getX(vertex)*scale,altitude,attr.getZ(vertex)*scale],offset);
      }
      else if(name==='normal')values.set([0,1,0],offset);
      else if(name==='color'){
        const color=ring===0?new T.Color(attr.getX(vertex),attr.getY(vertex),attr.getZ(vertex)).lerp(background,.8):background;
        values.set([color.r,color.g,color.b],offset);
      }
      else if(name==='waterMask'){
        const blur=ring===0?4:18;
        let wet=0;
        for(let j=-blur;j<=blur;j++)wet+=attr.getX(perimeter[(i+j+count)%count]);
        values[offset]=wet/(2*blur+1);
      }
    }
    geometry.setAttribute(name,new T.BufferAttribute(values,size));
  }
  geometry.deleteAttribute('uv');
  for(const [i,a] of perimeter.entries()){
    const j=(i+1)%count,b=perimeter[j],middleA=start+i,middleB=start+j;
    indices.push(a,b,middleB,a,middleB,middleA,middleA,middleB,middleB+count,middleA,middleB+count,middleA+count);
  }
}
export function createWorldTerrain(track,ground,data,material){
  const ppm=track.pixelsPerMeter||1,b=track.bounds,radius=landscapeRadius(data),padding=(radius+100)*ppm,origin={x:b.x+b.width/2,y:b.y+b.height/2},width=b.width+2*padding,height=b.height+2*padding,spacing=radius>1000?32:24;
  const nx=Math.ceil(width/(spacing*ppm)),nz=Math.ceil(height/(spacing*ppm)),base=new T.PlaneGeometry(width,height,nx,nz);base.rotateX(-Math.PI/2);
  const p=base.attributes.position,distances=new Float32Array(p.count),color=new Float32Array(p.count*3),distanceAt=roadDistance(track),anchor=track.center[0];
  const coastalCircuit=data.entry.srtm.producerGranuleId.startsWith('N43');
  const datumM=gridHeight(data,anchor.x,anchor.y)-ground.sample(anchor.x,anchor.y).height,background=new T.Color(coastalCircuit?'#596958':material.color),earth=new T.Color(),low=new T.Color('#52774a'),high=new T.Color('#8b9573'),water=new T.Color('#335e69');
  const cover=createLandCoverIndex(data),palette={forest:new T.Color('#456847'),wood:new T.Color('#486c48'),park:new T.Color('#72915b'),grass:new T.Color('#91a66c'),meadow:new T.Color('#9aac6f'),farmland:new T.Color('#b2ad78'),orchard:new T.Color('#728854'),scrub:new T.Color('#7b8860'),water,basin:water,reservoir:water,residential:new T.Color('#a29d8e'),industrial:new T.Color('#a3a18e'),commercial:new T.Color('#aaa595')};
  const waterMask=new Float32Array(p.count);
  let min=Infinity,max=-Infinity;
  for(let i=0;i<p.count;i++){
    const x=p.getX(i)+origin.x,y=p.getZ(i)+origin.y,d=distanceAt(x,y),absolute=gridHeight(data,x/ppm,y/ppm),raw=absolute-datumM,w=smooth(clamp((d-120)/180,0,1));
    const edge=smooth(clamp((d-radius)/(coastalCircuit?420:90),0,1));
    const near= w<1 ? ground.visualHeight(x,y) : 0;
    const h=((near*(1-w)+raw*w)*(1-edge)-.12)*ppm;p.setY(i,h);distances[i]=d;min=Math.min(min,h/ppm);max=Math.max(max,h/ppm);
    earth.copy(low).lerp(high,clamp((absolute-data.entry.grid.absoluteRangeM[0])/Math.max(1,data.entry.grid.absoluteRangeM[1]-data.entry.grid.absoluteRangeM[0]),0,1)*.65);
    // Coastal tint is an inference from zero-elevation samples, not a water map.
    const coastal=coastalCircuit&&absolute<=.15&&d>160;
    const area=cover.at(x/ppm,y/ppm);if(area&&palette[area.kind]){earth.lerp(palette[area.kind],smooth(clamp((d-18)/70,0,1)));earth.multiplyScalar(.94+((area.osmWay%17)/17)*.12);}
    const mappedWater=palette[area?.kind]===water;
    waterMask[i]=area&&edge===0?Number(mappedWater):Math.max(Number(coastal),mappedWater?1-edge:0);
    earth.lerp(background,edge);color.set([earth.r,earth.g,earth.b],i*3);
  }
  base.setAttribute('color',new T.BufferAttribute(color,3));base.setAttribute('waterMask',new T.BufferAttribute(waterMask,1));base.computeVertexNormals();
  const near=[],far=[];for(let i=0;i<base.index.count;i+=3){const tri=[base.index.getX(i),base.index.getX(i+1),base.index.getX(i+2)];(tri.some(k=>distances[k]<96)?near:far).push(...tri);}
  const group=new T.Group();group.name='nasa-srtm-landscape';material.dispose();
  const materials=[new T.MeshLambertMaterial({vertexColors:true,side:T.DoubleSide,depthWrite:false}),new T.MeshLambertMaterial({vertexColors:true,side:T.DoubleSide})];
  for(const surface of materials){
    surface.customProgramCacheKey=()=>`terrain-surface-${ppm}`;
    surface.onBeforeCompile=shader=>{
    shader.vertexShader='attribute float waterMask; varying float surfaceWater; varying vec3 surfacePosition;\n'+shader.vertexShader.replace('#include <begin_vertex>',`
      #include <begin_vertex>
      surfaceWater=waterMask;
      surfacePosition=(modelMatrix*vec4(position,1.)).xyz;
    `);
    shader.fragmentShader='varying float surfaceWater; varying vec3 surfacePosition;\n'+SURFACE_DETAIL_GLSL+shader.fragmentShader.replace('#include <opaque_fragment>',`
      vec2 metres=surfacePosition.xz/${ppm.toFixed(8)};
      float land=surfaceDetail(metres,1.9,.21,.17);
      land+=(surfaceNoise(metres*.027)-.5)*.15;
      outgoingLight*=land;
      float wet=smoothstep(.30,.76,surfaceWater);
      if(wet>0.){
        vec3 sight=cameraPosition-surfacePosition;
        vec3 eye=normalize(sight);
        float distanceFade=1.-smoothstep(65.,850.,length(sight)/${ppm.toFixed(8)});
        float swell=cos(dot(metres,vec2(.24,.11))+sin(metres.y*.09));
        float wave=cos(dot(metres,vec2(-.41,.85))+cos(metres.x*.17));
        vec3 normal=normalize(vec3((swell*.038-wave*.019)*distanceFade,1.,(wave*.049+swell*.018)*distanceFade));
        float grazing=pow(1.-clamp(dot(eye,normal),0.,1.),4.);
        vec3 sun=normalize(vec3(-.43,.67,.49));
        float glint=pow(max(0.,dot(normal,normalize(eye+sun))),48.);
        float variation=surfaceNoise(metres*.018);
        vec3 base=mix(vec3(.017,.113,.151),vec3(.027,.145,.185),variation);
        vec3 sea=mix(base,vec3(.34,.53,.69),grazing)+vec3(.36,.27,.17)*glint;
        sea+=(swell+wave)*distanceFade*vec3(.004,.010,.012);
        outgoingLight=mix(outgoingLight,sea,wet);
      }
      #include <opaque_fragment>
    `);
    };
  }
  const geometries=[near,far].map((indices,i)=>{
    const g=new T.BufferGeometry();
    for(const [name,attr] of Object.entries(base.attributes))g.setAttribute(name,attr);
    // Taper the coastal relief and carry the sea past the DEM perimeter.
    // The continuation is visual and adds no measured samples.
    if(i===1&&coastalCircuit)extendCoastalBackdrop(g,indices,nx,nz,ppm,background);
    g.setIndex(indices);g.computeBoundingSphere();return g;
  });
  geometries.forEach((g,i)=>{const mesh=new T.Mesh(g,materials[i]);mesh.renderOrder=i?-9:-8;group.add(mesh);});
  // PlaneGeometry's diagonal is shared by this sampler and both draw batches.
  const sample=(at,x,y)=>{
    const u=clamp((x-origin.x+width/2)/width*nx,0,nx-.000001),v=clamp((y-origin.y+height/2)/height*nz,0,nz-.000001),ix=Math.floor(u),iz=Math.floor(v),fx=u-ix,fz=v-iz,a=iz*(nx+1)+ix,h00=at(a),h10=at(a+1),h01=at(a+nx+1),h11=at(a+nx+2);
    return fx+fz<=1?h00+(h10-h00)*fx+(h01-h00)*fz:h11+(h01-h11)*(1-fx)+(h10-h11)*(1-fz);
  };
  const elevation=i=>p.getY(i), wetness=i=>waterMask[i];
  const heightAt=(x,y)=>sample(elevation,x,y);
  const waterAt=(x,y)=>sample(wetness,x,y);
  const footprint=[];
  // Fit what the requested 1 km band actually draws, not the blank fade margin.
  for(let i=0;i<p.count;i+=7)if(distances[i]<=radius)footprint.push({x:p.getX(i)+origin.x,y:p.getZ(i)+origin.y,height:p.getY(i)});
  group.userData={heightAt,waterAt,distanceAt,data,footprint,landCover:cover,info:{revision:data.manifest.revision,source:'NASA SRTMGL1 v003',coverageM:radius,sampleSpacingM:spacing,landCoverAreas:cover.areas.length,estimatedRegistration:true,rmseM:data.entry.registration.rmseM,blendM:[120,300],verticalScale:1,sourceAbsoluteRangeM:data.entry.grid.absoluteRangeM,renderedRangeM:[min,max],vertices:geometries[1].attributes.position.count,triangles:(near.length+far.length)/3,drawCalls:2,coastalBackdropEstimated:coastalCircuit,physicalSurfaceUnchanged:true},dispose(){for(const g of geometries)g.dispose();base.dispose();for(const m of materials)m.dispose();group.removeFromParent();}};
  return group;
}
