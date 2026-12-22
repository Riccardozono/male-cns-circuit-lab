// Compile-time conversion only. The .exe reads its embedded mesh data offline.
import './bake-cockpit.mjs';
import {coverMap,plantScene} from './landscape.mjs';
import {detailDistrict} from './architecture.mjs';
import fs from 'node:fs';
import path from 'node:path';
import {gzipSync} from 'node:zlib';
import {createRequire} from 'node:module';
import * as T from '../outputs/vendor/three.module.js';
import {curbGeometry,roadGeometry, edgePaintGeometry, groundMesh} from '../outputs/circuit-3d.mjs';
import {Terrain,drape,terrainMesh,refineRoad} from '../outputs/terrain-3d.mjs';
import {createTrackScenery} from '../outputs/track-scenery.mjs';
import {createWorldTerrain} from '../outputs/world-terrain.mjs';
import {createTrackFacilities} from '../outputs/track-facilities.mjs';
import {createDistrictBuildings} from '../outputs/district-buildings.mjs';
import {vegetationPlan} from '../outputs/vegetation.mjs';
import {buildingPlan} from '../outputs/buildings.mjs';
const require=createRequire(import.meta.url);
const simulation=require('../outputs/simulation.js'),legacy=require('../outputs/legacy-models.js'),tracks=require('../outputs/track-renderer.js');
const graph=legacy.buildV2(require('../outputs/data/connectome.json')),circuits=require('../outputs/data/circuits.json');
const manifest=require('../outputs/data/landscape/manifest.json');
const dataPath=new URL('../outputs/data/landscape/',import.meta.url);

function landscape(id) {
  const entry=manifest.circuits[id];
  if(!entry)return null;
  const bytes=fs.readFileSync(new URL(entry.grid.file,dataPath));
  const heights=new Float32Array(bytes.buffer.slice(bytes.byteOffset,bytes.byteOffset+bytes.byteLength));
  return {manifest,entry,heights,places:require('../outputs/data/landscape/'+entry.placesFile)};
}

// Project road vertices once at build time. Signed metres along and across
// the course keep tyre wear and paint attached to the triangulated asphalt.
function roadCoordinates(geometry,track,origin) {
  // The flat training course otherwise has triangles spanning entire bends.
  {
    geometry=refineRoad(geometry,16*(track.pixelsPerMeter||1));
    geometry.computeVertexNormals();
  }
  const pos=geometry.getAttribute('position'), center=track.center;
  const ppm=track.pixelsPerMeter||1;
  let length=0;
  const segments=center.map((a,i)=>{
    const b=center[(i+1)%center.length], dx=b.x-a.x,dy=b.y-a.y;
    const size=Math.hypot(dx,dy), start=length;
    length+=size;
    return {a,dx,dy,size,start};
  }).filter(s=>s.size>0);
  const coords=new Float32Array(pos.count*2);
  function nearest(x,y){
    let chosen;
    let best=Infinity;
    for(const segment of segments){
      const {a,dx,dy,size}=segment;
      const u=x-a.x,v=y-a.y;
      const t=Math.max(0,Math.min(1,(u*dx+v*dy)/(size*size)));
      const d=(u-t*dx)**2+(v-t*dy)**2;
      if(d>=best)continue;
      best=d;
      chosen=segment;
    }
    return chosen;
  }
  function project(p,i,{a,dx,dy,size,start}){
    const u=p.getX(i)+origin.x-a.x,v=p.getZ(i)+origin.y-a.y;
    const along=start+(u*dx+v*dy)/size;
    return [(v*dx-u*dy)/(size*ppm),(start>length/2?along-length:along)/ppm];
  }
  for(let i=0;i<pos.count;i++){
    const segment=nearest(pos.getX(i)+origin.x,pos.getZ(i)+origin.y);
    coords.set(project(pos,i,segment),2*i);
  }
  geometry.setAttribute('uv',new T.BufferAttribute(coords,2));
  // Unwrap triangles crossing the half-lap seam away from the start line.
  const result=geometry.index?geometry.toNonIndexed():geometry;
  const uv=result.getAttribute('uv'),p=result.getAttribute('position');
  for(let i=0;i<uv.count;i+=3){
    const a=uv.getY(i),b=uv.getY(i+1),c=uv.getY(i+2);
    // Across a hairpin two different straights can be nearest to opposite
    // corners. Use one tangent at the centroid instead of blending branches.
    if(Math.max(a,b,c)-Math.min(a,b,c)>40){
      const x=(p.getX(i)+p.getX(i+1)+p.getX(i+2))/3;
      const y=(p.getZ(i)+p.getZ(i+1)+p.getZ(i+2))/3;
      const segment=nearest(x+origin.x,y+origin.y);
      for(let j=i;j<i+3;j++)uv.setXY(j,...project(p,j,segment));
    }
  }
  return result;
}

function encodeMesh(mesh, kind) {
  const geometry=mesh.geometry,positions=geometry.getAttribute('position'),normals=geometry.getAttribute('normal');
  const tints=geometry.getAttribute('color'),wet=geometry.getAttribute('waterMask'),indices=geometry.index;
  const copies=mesh.isInstancedMesh?mesh.count:1;
  if(!copies || !positions.count)return null;
  const head=Buffer.alloc(12);
  head.writeUInt32LE(positions.count*copies,0);
  head.writeUInt32LE((indices?.count||0)*copies,4);
  const styles={'scenery-asphalt':2,'scenery-shoulder':2,'scenery-gravel':3,
    'scenery-concrete':5,'curb':6,'edge-paint':7,'facades':8,'rooftops':9};
  const style=wet?1:styles[mesh.name]??(kind===1||kind===3?4:0);
  head.writeUInt32LE(kind|(mesh.isLineSegments?256:0)|(style<<16),8);
  const vertices=new Float32Array(positions.count*copies*10),index=new Uint32Array((indices?.count||0)*copies);
  const matrix=new T.Matrix4(),normalMatrix=new T.Matrix3(),v=new T.Vector3(),axis=new T.Vector3(),color=new T.Color(),instanceColor=new T.Color();
  for(let n=0;n<copies;n++){
    matrix.copy(mesh.matrixWorld);
    if(mesh.isInstancedMesh){const local=new T.Matrix4();mesh.getMatrixAt(n,local);matrix.multiply(local);}
    normalMatrix.getNormalMatrix(matrix);
    if(mesh.isInstancedMesh&&mesh.instanceColor)mesh.getColorAt(n,instanceColor);else instanceColor.set(0xffffff);
    for(let i=0;i<positions.count;i++){
      v.fromBufferAttribute(positions,i).applyMatrix4(matrix);
      if(normals)axis.fromBufferAttribute(normals,i).applyNormalMatrix(normalMatrix);else axis.set(0,1,0);
      color.copy(mesh.material.color??new T.Color('#646d72')).multiply(instanceColor);
      if(tints)color.multiply(new T.Color().fromBufferAttribute(tints,i));
      vertices.set([v.x,v.y,v.z,axis.x,axis.y,axis.z,color.r,color.g,color.b,wet?wet.getX(i):0],(n*positions.count+i)*10);
    }
    if(indices)for(let i=0;i<indices.count;i++)index[n*indices.count+i]=n*positions.count+indices.getX(i);
  }
  const chunks=[head,Buffer.from(vertices.buffer)];
  if((kind===0 && style===2) || style===8)chunks.push(Buffer.from(geometry.getAttribute('uv').array.buffer));
  return [...chunks,Buffer.from(index.buffer)];
}

const filenames = {
  tree:'trees-supplied-v1.glb', european:'trees-european-v1.glb', oak:'tree-oak-v1.glb',
  monaco:'monaco-building-v1.glb', 'le-mans':'le-mans-house-v1.glb',
};
const variants = Object.fromEntries(Object.entries(filenames).map(([id, file]) => {
  const bytes = fs.readFileSync(new URL('../outputs/assets/' + file, import.meta.url));
  const gltf = JSON.parse(bytes.subarray(20, 20 + bytes.readUInt32LE(12)));
  const grouped = new Map();
  for (const node of gltf.nodes) {
    if (node.mesh === undefined || node.extras?.lod === undefined) continue;
    const {variant, unitSize, lod} = node.extras;
    if (!grouped.has(variant)) grouped.set(variant, {size: unitSize, meshes:[[],[]]});
    grouped.get(variant).meshes[lod].push(node.mesh);
  }
  return [id, [...grouped.values()]];
}));

function decorations(track, id, model, scenery, floor, terrain, origin, facilities, districts, data) {
  const ppm = track.pixelsPerMeter || 1;
  const exclusions = [...facilities.plan.placements, ...districts?.plan.placements || []];
  const city = variants[id] ? buildingPlan(track, model, scenery.plan, floor, variants[id][0].size, exclusions) : null;
  const plan = vegetationPlan(track, model, scenery.plan, floor, [...exclusions,...city?.placements || []], data);
  const props = [];
  const place = (asset, index, p, size, shrub=false) => {
    const group = variants[asset][index % variants[asset].length];
    const radius = Math.max(group.size[0],group.size[2])*.5;
    const vegetation = ['oak','european','tree'].includes(asset);
    const scale = size ?? Math.min(p.height,p.radius/(vegetation ? radius : Math.hypot(group.size[0],group.size[2])*.5));
    const meshes = group.meshes;
    // Both LODs in the European pack contain the same 8 triangles.
    props.push({asset, shrub, meshes:asset==='european'?[meshes[0],[]]:meshes,
      position:[p.x-origin.x,p.groundY,p.y-origin.y], yaw:p.yaw, scale});
  };
  for (const p of city?.placements || []) place(id,0,p);
  const {plants,group}=plantScene(track,origin,terrain,scenery,plan,id,place);
  const trees=plants.filter(p=>!p.bush);
  const landmarks = facilities.focuses.map(p=>({label:p.label,
    point:[p.x,p.groundY+p.height*.35,p.y], scene_only:true,
    distance:(p.kind==='pit'?Math.max(34,p.width*.47):Math.max(65,p.width*1.45,p.depth*3))*ppm,
    yaw:p.yaw+Math.PI+(p.kind==='pit' ? .39 : 0),pitch:p.kind==='pit' ? .19 : .42}));
  const house = id==='le-mans' && districts?.plan.placements.find(p=>p.corners.length===4 && p.height<=10 &&
    p.radius>6 && p.radius<10 && floor.distanceAt(p.x,p.y)<80);
  const district = house || (districts?.plan.placements.find(p=>p.height>14 && p.radius>8 && p.radius<26 && floor.distanceAt(p.x,p.y)<95) ?? districts?.plan.placements[0]);
  if (district) landmarks.unshift({label:'Edifici OSM · dettagli schematici',
    point:[district.x,district.groundY+district.height*.35,district.y],scene_only:true,
    distance:house ? 31 : Math.max(55,district.radius*3),yaw:-.62,pitch:.37});
  // Prefer a contiguous stand over an isolated tree near the starting grid.
  const groves=new Map();
  for(const tree of trees){
    if(!tree.woodland) continue;
    const key=Math.floor(tree.x/(75*ppm))+','+Math.floor(tree.y/(75*ppm));
    if(!groves.has(key)) groves.set(key,[]);
    groves.get(key).push(tree);
  }
  const start=track.center[0];
  const score=cell=>cell.length/(1+Math.hypot(cell[0].x-start.x,cell[0].y-start.y)/(ppm*8000));
  const grove=[...groves.values()].sort((a,b)=>score(b)-score(a))[0];
  const center=grove?.reduce((a,p)=>({x:a.x+p.x/grove.length,y:a.y+p.y/grove.length}),{x:0,y:0});
  const gap=p=>(p.x-center.x)**2+(p.y-center.y)**2;
  const patch=grove?.reduce((a,b)=>gap(a)<gap(b)?a:b);
  if (patch) landmarks.unshift({label:'Bosco · alberi Sketchfab',point:[patch.x,patch.groundY+patch.height*.4,patch.y],
    scene_only:true,distance:78*ppm,yaw:2.3,pitch:.54});
  if (data && terrain.userData.footprint.length) {
    const pts=terrain.userData.footprint;
    const cx=pts.reduce((n,p)=>n+p.x,0)/pts.length,cy=pts.reduce((n,p)=>n+p.y,0)/pts.length;
    let xx=0,yy=0,xy=0,radius=0;
    for(const p of pts){const dx=p.x-cx,dy=p.y-cy;xx+=dx*dx;yy+=dy*dy;xy+=dx*dy;radius=Math.max(radius,Math.hypot(dx,dy));}
    landmarks.unshift({label:`Paesaggio · fascia ${(data.entry.coverageM || 1000)/1000} km (NASA SRTM)`,
      point:[cx,0,cy],scene_only:true,distance:radius*2.15,yaw:-.5*Math.atan2(2*xy,xx-yy),pitch:.9});
  }
  return {layout:{props, landmarks},group,cover:coverMap(track,origin,data,plants,[...districts?.plan.placements||[],...city?.placements||[]],id)};
}

function bake(id) {
  const sim=new simulation.Simulation(graph,{circuits,circuitId:id,population:1}),track=sim.track;
  const model=tracks.buildModel(track,sim.circuit),size=track.bounds,origin={x:size.x+size.width/2,y:size.y+size.height/2};
  const ground=Terrain.forTrack(track),data=landscape(id),scenery=createTrackScenery(track,model,origin);
  const terrain=data?createWorldTerrain(track,ground,data,scenery.groundMaterial()):terrainMesh(track,scenery.groundMaterial(),ground);
  const backdropMaterial=scenery.groundMaterial();
  if(data?.entry.srtm.producerGranuleId.startsWith('N43'))backdropMaterial.color.set('#596958');
  const backdrop=groundMesh(size,backdropMaterial,ground.ppm);
  backdrop.position.y=new T.Box3().setFromObject(terrain).min.y-.25;
  const meshGroups=[[terrain,1],[backdrop,3]];
  const floor={...ground,visualHeight:(x,y)=>terrain.userData.heightAt(x,y)/ground.ppm,distanceAt:terrain.userData.distanceAt};
  const facilities=createTrackFacilities(track,model,scenery.plan,floor,origin);
  const districts=data?createDistrictBuildings(track,scenery.plan,floor,data?origin:undefined,data,facilities.plan.placements):null;
  for(const mesh of scenery.group.children)drape(mesh.geometry,origin,ground);
  const road=new T.Mesh(roadCoordinates(roadGeometry(track,origin),track,origin),new T.MeshLambertMaterial({color:model.theme.road}));
  road.name='scenery-asphalt';
  const paint=new T.Mesh(drape(edgePaintGeometry(track,origin),origin,ground),new T.MeshBasicMaterial({color:0xdedbd1}));
  paint.name='edge-paint';
  for(const [index,geometry] of curbGeometry(model,track,origin,simulation.onRoad).entries()){
    if(!geometry.getAttribute('position').count)continue;
    const curb=new T.Mesh(drape(geometry,origin,ground),new T.MeshLambertMaterial({color:model.theme.curbColors[index]}));
    curb.name='curb';
    meshGroups.push([curb,2]);
  }
  meshGroups.push([scenery.group,2],[facilities.group,2],[road,0],[paint,0]);
  if(districts){
    detailDistrict(districts,floor,origin,id);
    meshGroups.push([districts.group,2]);
  }
  const {layout,group:grass,cover}=decorations(track,id,model,scenery,floor,terrain,origin,facilities,districts,data);
  meshGroups.push([grass,4]);
  const packed=[];
  for(const [group,kind] of meshGroups){
    group.updateMatrixWorld(true);
    group.traverse(object=>{
      if(object.isMesh||object.isLineSegments){const encoded=encodeMesh(object,kind);if(encoded)packed.push(encoded);}
    });
  }

  fs.writeFileSync(path.join(process.argv[2],id+'.layout.json.gz'),gzipSync(JSON.stringify(layout),{level:3}));
  const header=Buffer.alloc(12);header.write('MLE6');header.writeUInt32LE(packed.length,4);header.writeFloatLE(ground.ppm,8);
  const result=gzipSync(Buffer.concat([header,...packed.flat(),cover]),{level:3});
  fs.writeFileSync(path.join(process.argv[2],id+'.mle.gz'),result);
  console.log(id,packed.length+' mesh',layout.props.length+' oggetti',result.length+' byte');
}

for(const id of ['lab','monza','monaco','le-mans'])bake(id);
