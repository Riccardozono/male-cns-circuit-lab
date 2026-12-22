// Build-time extraction from the supplied 992. Keep the two moving assemblies
// separate, with static gauges and opaque placeholder windows removed.
import fs from 'node:fs';
import path from 'node:path';
import * as T from '../outputs/vendor/three.module.js';

const source = fs.readFileSync(new URL('../outputs/assets/porsche-992-gt3-r-supplied.glb', import.meta.url));
const end = 20 + source.readUInt32LE(12);
const g = JSON.parse(source.subarray(20, end));
const bin = source.subarray(end + 8);
const out = {
  asset:g.asset, scene:0, scenes:[{nodes:[]},{nodes:[]}], nodes:[], meshes:[],
  materials:[], textures:[], images:[], accessors:[], bufferViews:[], buffers:[]
};
const chunks = [];
let length = 0;
function remap(target, make) {
  const ids = new Map();
  return i => {
    if (!ids.has(i)) ids.set(i, target.push(make(i)) - 1);
    return ids.get(i);
  };
}
function copyView(v) {
  const start = v.byteOffset || 0;
  const offset = length, pad = (4 - v.byteLength % 4) % 4;
  chunks.push(bin.subarray(start, start + v.byteLength), Buffer.alloc(pad));
  length += v.byteLength + pad;
  return out.bufferViews.push({...v, byteOffset:offset}) - 1;
}
// The file shares large buffers between the body, wheels and cabin.
// Keep only the ranges actually used by the interior.
const accessor = remap(out.accessors, i => {
  const a = g.accessors[i], v = g.bufferViews[a.bufferView];
  const stride = v.byteStride || (a.componentType === 5125 ? 4 : 2);
  const bufferView = copyView({...v,byteOffset:(v.byteOffset||0)+(a.byteOffset||0),byteLength:a.count*stride});
  return {...a,byteOffset:0,bufferView};
});
const texture = remap(out.textures, i => {
  const image = g.images[g.textures[i].source];
  return {source:out.images.push({...image, bufferView:copyView(g.bufferViews[image.bufferView])}) - 1};
});
const finishes = [
  [/METAL/, .32, .68, .32],
  [/CARBON/i, .042, .22, .39],
  [/FOAM|ALCANTARA/, .023, 0, .98],
  [/DASH/, .034, 0, .86],
  [/CABLES|BORRACHAS/, .013, 0, .73],
  [/MANG/, .093, .22, .48],
  [/MIRROR/, .11, .38, .23],
  [/.*/, .05, .06, .56]
];
const material = remap(out.materials, i => {
  const {name, pbrMetallicRoughness:pbr, normalTexture} = g.materials[i];
  const [,gray,metallicFactor,roughnessFactor] = finishes.find(([re]) => re.test(name));
  const paint = {metallicFactor,roughnessFactor};
  const m = {name:name === "MIRROR" ? "CockpitRearView" : name,doubleSided:true,pbrMetallicRoughness:paint};
  if (pbr.baseColorTexture && name !== 'MIRROR') {
    paint.baseColorTexture = {index:texture(pbr.baseColorTexture.index)};
    if (normalTexture) m.normalTexture = {index:texture(normalTexture.index)};
    if (/DECALS|NET/.test(name)) Object.assign(m,{alphaMode:'MASK',alphaCutoff:.42});
  } else paint.baseColorFactor = [gray*.95,gray,gray*1.04,1];
  return m;
});

// All three surfaces sample a single horizontal rear panorama. The source
// uses +X towards the left, so increasing U reverses the rear camera view.
function mirrorUV(i, p) {
  const a = g.accessors[p.attributes.POSITION], v = g.bufferViews[a.bufferView];
  const uv = g.accessors[p.attributes.TEXCOORD_0], dest = g.bufferViews[uv.bufferView];
  const center = i===328 ? .5 : i===161 ? .852 : .148;
  const span = i===328 ? .62 : .285;
  const lo = [center-span/2,i===328 ? .21 : .07], hi = [center+span/2,i===328 ? .79 : .93];
  for(let n=0;n<a.count;n++){
    const offset = (v.byteOffset||0)+(a.byteOffset||0)+n*v.byteStride;
    const target = (dest.byteOffset||0)+(uv.byteOffset||0)+n*dest.byteStride;
    const x = (bin.readFloatLE(offset)-a.min[0])/(a.max[0]-a.min[0]);
    const y = (bin.readFloatLE(offset+4)-a.min[1])/(a.max[1]-a.min[1]);
    bin.writeFloatLE(lo[0]+x*span,target);
    bin.writeFloatLE(hi[1]-y*(hi[1]-lo[1]),target+4);
  }
  uv.min = lo;
  uv.max = hi;
}

// Source +Z forward, +X left, parent units 1/100 m. Bevy +X forward, +Z right.
const basis = new T.Matrix4().makeRotationY(Math.PI/2).scale(new T.Vector3(100,100,100));
const pivot = new T.Matrix4().makeTranslation(-.197,-.723,.306);
// Shell, nets, door cards, switches and mirror housings close the cabin
// around the HR interior. Exclude exterior wheels, lights and tinted glass.
const shell = new Set([63,67,108,145,151,153,155,157,159,161,166,168,174,176,178,180,182,333,335]);
const skip = new Set([201,209,215,224,226,228,242,244]);
function visit(i, parent, interior=false, wheel=false) {
  const n = g.nodes[i];
  const local = n.matrix ? new T.Matrix4().fromArray(n.matrix) : new T.Matrix4().compose(
    new T.Vector3(...n.translation||[0,0,0]), new T.Quaternion(...n.rotation||[0,0,0,1]),
    new T.Vector3(...n.scale||[1,1,1]));
  const matrix = parent.clone().multiply(local);
  interior ||= i === 185;
  wheel ||= i === 190;
  if (n.mesh !== undefined && (interior || shell.has(i)) && !skip.has(i) && (i < 262 || i >= 327)) {
    const primitives = g.meshes[n.mesh].primitives.map(p => {
      if (g.materials[p.material].name === 'MIRROR') mirrorUV(i,p);
      const attributes = {};
      for (const key of ['POSITION','NORMAL','TANGENT','TEXCOORD_0']) {
        if (key in p.attributes) attributes[key] = accessor(p.attributes[key]);
      }
      return {attributes,indices:accessor(p.indices),material:material(p.material)};
    });
    const mesh = out.meshes.push({primitives}) - 1;
    const pose = wheel ? pivot.clone().multiply(matrix) : matrix;
    out.scenes[+wheel].nodes.push(out.nodes.push({mesh,name:n.name,matrix:pose.toArray()}) - 1);
  }
  for (const child of n.children||[]) visit(child,matrix,interior,wheel);
}
for (const root of g.scenes[0].nodes) visit(root,basis);
if (out.scenes[0].nodes.length < 20 || out.scenes[1].nodes.length !== 4)
  throw new Error('Unexpected Porsche interior hierarchy');
out.buffers.push({byteLength:length});
const json = Buffer.from(JSON.stringify(out));
const padded = Buffer.concat([json,Buffer.alloc((4-json.length%4)%4,32)]);
const header = Buffer.alloc(20), binary = Buffer.alloc(8);
header.write('glTF'); header.writeUInt32LE(2,4);
header.writeUInt32LE(28+padded.length+length,8);
header.writeUInt32LE(padded.length,12); header.write('JSON',16);
binary.writeUInt32LE(length); binary.write('BIN',4);
fs.writeFileSync(path.join(process.argv[2],'cockpit.glb'),Buffer.concat([header,padded,binary,...chunks]));
