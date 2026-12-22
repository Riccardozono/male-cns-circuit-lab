import * as T from '../outputs/vendor/three.module.js';

// Reuse the footprint generator's actual wall coordinates. A bay spans
// one floor in V and one window in U. Integer offsets distinguish neighbours.
export function detailDistrict(district, ground, origin, id) {
  const [walls, roofs] = district.group.children;
  walls.name = 'facades';
  roofs.name = 'rooftops';
  // Near-collinear footprint vertices can flip a flat triangle when rounded
  // to float32. Correct the winding on the final non-indexed mesh.
  const positions = roofs.geometry.getAttribute('position');
  const normals = roofs.geometry.getAttribute('normal');
  for (let i=0; i<positions.count; i+=3) {
    if (normals.getY(i) >= 0) continue;
    const a = new T.Vector3().fromBufferAttribute(positions,i+1);
    const b = new T.Vector3().fromBufferAttribute(positions,i+2);
    positions.setXYZ(i+1,b.x,b.y,b.z);
    positions.setXYZ(i+2,a.x,a.y,a.z);
    for (let j=i; j<i+3; ++j) normals.setXYZ(j,0,1,0);
  }
  const bounds = walls.geometry.getAttribute('facadeBounds');
  const levels = walls.geometry.getAttribute('facadeFloor');
  const uv = new Float32Array(bounds.count * 2);
  for (let i=0; i<bounds.count; ++i) {
    const w = bounds.getZ(i), h = bounds.getW(i);
    if (w < 2.45 || h < 2.5) continue;
    uv[i*2] = 1 + levels.getY(i)*64 + bounds.getX(i)/w * Math.max(1,Math.round(w/3.35));
    uv[i*2+1] = bounds.getY(i)/h * levels.getX(i);
  }
  walls.geometry.setAttribute('uv',new T.BufferAttribute(uv,2));

  // Bound the near-field geometry independently of population and map size.
  const ppm = ground.ppm, budget = 14500;
  const detail = new T.InstancedMesh(new T.BoxGeometry(),new T.MeshLambertMaterial(),budget);
  const object = new T.Object3D(), tint = new T.Color();
  detail.count = 0;
  detail.name = 'architectural-trim';
  const slopes = [], colors = [];
  function pitchedRoof(p,edges,sign) {
    // Limit hip roofs to roughly rectangular, low-rise houses. Retain the
    // triangulated original as an attic floor underneath the four slopes.
    if(id==='monaco' || p.corners.length!==4 || edges.length!==4 ||
       p.height/ppm>12 || edges[0].w>29 || edges[3].w<4 || edges[2].w>16) return false;
    const ring=p.corners;
    for(let i=0;i<4;i++){
      const a=ring[i], b=ring[(i+1)%4], c=ring[(i+2)%4];
      const u=new T.Vector2(b.x-a.x,b.y-a.y).normalize();
      const v=new T.Vector2(c.x-b.x,c.y-b.y).normalize();
      if(Math.abs(u.dot(v))>.18) return false;
    }
    const length=edges[0].w, width=edges[2].w, ridge=Math.max(0,length-width*.78)*.5;
    const ux=edges[0].dx/length, uz=edges[0].dz/length;
    const high=p.groundY+p.height+Math.min(3.2,width*.31)*ppm;
    const roofTint=new T.Color((id==='monza' ? [0xa65436,0xb56949,0x985444] :
      [0x515e69,0x626367,0x9a5841])[p.osmWay%3]);
    const at=i=>ring[(ring.indexOf(edges[0].a)+i)%4];
    const eave=i=>new T.Vector3(at(i).x-origin.x,p.groundY+p.height+.16*ppm,at(i).y-origin.y);
    const peak=t=>new T.Vector3(p.x-origin.x+t*ridge*ux,high,p.y-origin.y+t*ridge*uz);
    const a=peak(-1),b=peak(1);
    function face(x,y,z){
      const pts=sign>0?[x,z,y]:[x,y,z];
      for(const pt of pts){slopes.push(...pt.toArray());colors.push(...roofTint.toArray());}
    }
    face(eave(0),eave(1),b); face(eave(0),b,a);
    face(eave(1),eave(2),b);
    face(eave(2),eave(3),a); face(eave(2),a,b);
    face(eave(3),eave(0),a);
    return true;
  }
  const nearby = district.plan.placements.map(p=>({p,d:ground.distanceAt(p.x,p.y)-p.radius/ppm}))
    .filter(({d})=>d < 245).sort((a,b)=>a.d-b.d);
  for (const {p,d} of nearby) {
    if (detail.count >= budget-100) break;
    const ring = p.corners, height = p.height/ppm;
    const floors = Math.max(1,Math.floor(height/3.1)), step = height/floors;
    const sign = Math.sign(ring.reduce((area,a,i)=>{
      const b = ring[(i+1)%ring.length];
      return area + a.x*b.y - b.x*a.y;
    },0)) || 1;
    const stone = p.osmWay%2 ? 0xddd4c3 : 0xbfb8ab;
    const metal = p.osmWay%3 ? 0x42545b : 0x746e60;
    const edges = ring.map((a,i)=>{
      const b=ring[(i+1)%ring.length], dx=b.x-a.x, dz=b.y-a.y;
      return {a,dx,dz,w:Math.hypot(dx,dz)/ppm};
    }).filter(e=>e.w>2.45).sort((a,b)=>b.w-a.w);
    const pitched=pitchedRoof(p,edges,sign);
    for(const [index,{a,dx,dz,w}] of edges.entries()){
      if (detail.count >= budget-100) break;
      object.rotation.y = -Math.atan2(dz,dx);
      function box(u,y,out,width,high,depth,color) {
        if (detail.count === budget) return;
        object.position.set(a.x-origin.x+(dx*u+sign*dz*out)/w,p.groundY+y*ppm,
                            a.y-origin.y+(dz*u-sign*dx*out)/w);
        object.scale.set(width*ppm,high*ppm,depth*ppm);
        object.updateMatrix();
        detail.setMatrixAt(detail.count,object.matrix);
        detail.setColorAt(detail.count++,tint.set(color));
      }
      box(w/2,height+.05,0,w+.12,.26,.38,stone);
      // Ground the entrances with paving, avoiding steep banks and near-track gaps.
      if(d>4 && d<135 && w>3) {
        const path=id==='monaco' ? 1.65 : 1.08;
        const heights=[.02,.5,.98].map(t=>ground.visualHeight(
          a.x+dx*t+sign*dz*path/w,a.y+dz*t-sign*dx*path/w)-p.groundY/ppm);
        if(heights.every(h=>h>-.85 && h<.08)){
          const depth=.16-Math.min(...heights);
          box(w/2,.095-depth/2,path/2,w+.06,depth,path,0x99978c);
          box(w/2,.032-depth/2,path,w,.16+depth,.14,0xb9b7ac);
          if(d<80) for(let j=1.6;j<w;j+=1.6)box(j,.099,path/2,.025,.014,path,0x6a6b63);
        }
      }
      if(pitched && index===0) {
        const rise=Math.min(3.2,edges[2].w*.31);
        box(w*.34,height+rise*.55,-edges[2].w*.36,.68,rise+1,.78,0x996c55);
        box(w*.34,height+rise*1.05+.54,-edges[2].w*.36,.82,.12,.92,metal);
      }
      if (d>165 || w<4.2) continue;
      box(w/2,height-.27,.07,w,.10,.24,metal);
      if (!pitched && index===0 && w>9 && p.radius>6*ppm) {
        // Roof service housing, cap and louvred vents on the long side.
        box(w*.5,height+.54,-1.7,2.4,1.08,1.32,0x999997);
        box(w*.5,height+1.12,-1.7,2.54,.12,1.44,stone);
        for(let l=0;l<4;l++) box(w*.5,height+.32+.15*l,-1.03,1.94,.075,.04,metal);
      }
      if (d>125 || index>5) continue;
      const bays=Math.max(1,Math.round(w/3.35)), span=w/bays;
      if (index===0) box(span*.5,step*.87,.46,span*.86,.13,1.04,metal);
      for(let f=1;f<floors && detail.count<budget-60;f++){
        const y=f*step;
        if (id==='monaco' && (p.osmWay%3!==0 || f%2===1)) {
          // Recesses between terraces, opaque floor, thin rails and uprights.
          const left=.34+(f%2 && bays>4 ? span : 0), right=w-.34;
          const center=(left+right)/2, width=right-left;
          box(center,y,.53,width,.18,1.18,stone);
          for(const h of [.36,.68,1.06]) box(center,y+h,1.04,width,.048,.052,metal);
          const posts=Math.ceil(width/1.58);
          for(let k=0;k<=posts;k++) box(left+width*k/posts,y+.56,1.04,.054,1.08,.054,metal);
          for(const end of [left,right]) box(end,y+1.06,.53,.055,.05,1.08,metal);
        } else {
          box(w/2,y,.04,w,.14,.23,stone);
          if(d<80) for(let j=0;j<bays;j++)
            box((j+.5)*span,y+step*.235,.102,span*.61,.105,.28,stone);
        }
      }
    }
  }
  if (slopes.length) {
    const geometry=new T.BufferGeometry();
    geometry.setAttribute('position',new T.Float32BufferAttribute(slopes,3));
    geometry.setAttribute('color',new T.Float32BufferAttribute(colors,3));
    geometry.computeVertexNormals();
    const hips=new T.Mesh(geometry,roofs.material);
    hips.name='rooftops';
    district.group.add(hips);
  }
  if (detail.count) district.group.add(detail);
}
