'use strict';
// node scripts/pets/export_v4.cjs
// Pixel-only Canvas subset for deterministic, dependency-free builds.
const fs = require('node:fs');
const path = require('node:path');
const {png} = require('./png.cjs');
const out = path.resolve(__dirname, '../../crates/ui/assets/pets');
const meta = require(path.join(out,'pets.json'));
const src = fs.readFileSync(path.join(__dirname,'cockpit_pets_studio_v4.html'),'utf8');
const slice = (a,b) => src.slice(src.indexOf(a),src.indexOf(b));
const rgb = c => Buffer.from(c.slice(1),'hex');
function canvas(width,height){
 const pixels=Buffer.alloc(width*height*4),stack=[];
 let x=0,y=0,s=1;
 const ctx={
  save(){stack.push([x,y,s])},
  restore(){[x,y,s]=stack.pop()},
  scale(dx){s*=dx},
  translate(dx,dy){x+=dx*s;y+=dy},
  createLinearGradient(a,b,c,h){
   const stops=[];
   return {addColorStop(i,color){stops[i]=rgb(color)},at(j){
    return stops[0].map((v,i)=>Math.round(v+(stops[1][i]-v)*Math.min(1,j/h)))
   }}
  },
  fillRect(left,top,w,h){
   const color=this.fillStyle;
   for(let j=Math.max(0,y+top);j<Math.min(height,y+top+h);j++){
    const c=typeof color==='string'?rgb(color):color.at(j);
    const a=(c[3]??255)/255;
    for(let i=Math.max(0,x+s*left-(s<0?w:0));i<Math.min(width,x+s*left+(s>0?w:0));i++){
     const off=4*(j*width+i);
     for(let n=0;n<3;n++)pixels[off+n]=Math.round(pixels[off+n]*(1-a)+c[n]*a)
     pixels[off+3]=255
    }
   }
  }
 };
 return {getContext:()=>ctx,pixels,encode:()=>png(width,height,pixels).toString('base64')}
}
const api = new Function('document',slice('let ctx','const pets=')+slice('const ink=','function render(')+
 'return {scene,variants,frame(c,p,k,m,t){ctx=c.getContext();draw(p,k,m,t)}}')({createElement:()=>canvas(144,120)});
const scenes=[0,1,2].map(i=>api.scene(i));
// Leave the legacy V3 states and PNGs intact. Both apps append these V4
// reactions to the state table before finding the nine gaze rows.
const effects=[{id:'dizzy',frames:8,ms:110},{id:'greet',frames:4,ms:165}];
meta.states.push(...effects);
const data={effects,scenes:scenes.map(s=>s.encode()),pets:{}};
const preview=canvas(576,480);
const ids=['gato','zorro','robot'];
const modes={idle:0,walk:7,climb:8,drag:9,eat:10,thinking:1,permission:3,error:4,done:5,pet:6,dizzy:11,greet:12};
const side=meta.frame;
// Use one pixel-aligned translation for a whole clip so bobbing and jumps survive.
function centerClip(frames){
 let left=side,top=side,right=-1,bottom=-1;
 for(const {pixels} of frames){
  for(let y=0;y<side;y++)for(let x=0;x<side;x++){
   if(!pixels[(y*side+x)*4+3])continue;
   left=Math.min(left,x);right=Math.max(right,x);
   top=Math.min(top,y);bottom=Math.max(bottom,y);
  }
 }
 if(right<left)throw new Error('Empty pet clip');
 const x=Math.floor((side-(right-left+1))/2);
 const y=Math.floor((side-(bottom-top+1))/2);
 return frames.map(({pixels})=>{
  const tile=canvas(side,side);
  for(let j=top;j<=bottom;j++){
   pixels.copy(tile.pixels,((y+j-top)*side+x)*4,(j*side+left)*4,(j*side+right+1)*4);
  }
  return tile;
 });
}
// Optional companion strip for Cluster: 16 columns, idle and working rows.
const companion=canvas(meta.pets.length*side,side*2);
for(const {id} of meta.pets){
 const k=ids.indexOf(id), scene=k<0?api.variants[id][3]:k;
 // Nine gaze directions use the exact V4 eye positions, including the blink.
 const atlas=canvas(meta.cols*side,(meta.states.length+9)*side);
 for(const [row,state] of meta.states.entries()){
  if(!(state.id in modes))continue;
  const frames=[];
  for(let f=0;f<state.frames;f++){
   const tile=canvas(side,side);
   const m=state.id==='thinking'&&f>=4?2:modes[state.id];
   const t=f===3&&state.id==='idle'?3350-710*Math.max(k,0):200+f*state.ms;
   const dx=m===1?(f<2?-1:1):m===3?1:0;
   api.frame(tile,{id:k<0?id:null,step:f,dx,dy:m===1?1:0},k,m,t);
   frames.push(tile);
  }
  for(const [f,tile] of centerClip(frames).entries()){
   if(!row&&!f){
    const index=Object.keys(data.pets).length;
    for(let y=0;y<120;y++)for(let x=0;x<144;x++){
     const dest=((Math.floor(index/4)*120+y)*576+index%4*144+x)*4;
     const off=(y*144+x)*4;
     scenes[scene].pixels.copy(preview.pixels,dest,off,off+4);
     if(x>=24&&x<120&&y>=12&&y<108){
      const pos=(Math.floor((y-12)/2)*48+Math.floor((x-24)/2))*4;
      if(tile.pixels[pos+3])tile.pixels.copy(preview.pixels,dest,pos,pos+4);
     }
    }
   }
   for(let j=0;j<side;j++){
    if(!f && (state.id==='idle'||state.id==='thinking')){
     const x=Object.keys(data.pets).length*side;
     const y=j+(state.id==='idle'?0:side);
     tile.pixels.copy(companion.pixels,(y*side*meta.pets.length+x)*4,j*side*4,(j+1)*side*4);
    }
    const offset=((row*side+j)*meta.cols+f)*side*4;
    tile.pixels.copy(atlas.pixels,offset,j*side*4,(j+1)*side*4)
   }
  }
 }
 for(let dir=0;dir<9;dir++){
  const frames=[];
  for(let f=0;f<4;f++){
   const tile=canvas(side,side);
   const t=f===3?3350-710*Math.max(k,0):200+f*185;
   api.frame(tile,{id:k<0?id:null,dx:dir%3-1,dy:Math.floor(dir/3)-1},k,0,t);
   frames.push(tile);
  }
  for(const [f,tile] of centerClip(frames).entries()){
   for(let j=0;j<side;j++){
    const dest=(((meta.states.length+dir)*side+j)*meta.cols+f)*side*4;
    tile.pixels.copy(atlas.pixels,dest,j*side*4,(j+1)*side*4);
   }
  }
 }
 data.pets[id]={scene,atlas:atlas.encode()}
}
fs.writeFileSync(process.argv[4]||path.join(out,'v4.json'),JSON.stringify(data,null,2)+'\n');
if(process.argv[3])fs.writeFileSync(process.argv[3],png(meta.pets.length*side,side*2,companion.pixels));
if(process.argv[2])fs.writeFileSync(process.argv[2],png(576,480,preview.pixels));
