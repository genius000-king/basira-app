const {listen}=window.__TAURI__.event;let ms=[],off,X=0,Y=0;
function draw(){document.body.innerHTML='<svg></svg>';const W=innerWidth,H=innerHeight,s=document.querySelector('svg');for(const m of ms){const [x0,y0,w,h]=m.box.map(v=>v/(m.scale||1)),x=x0-X,y=y0-Y,g=9,a=x-g,b=y-g,c=w+2*g,d=h+2*g,r=Math.min(d/2,26);
const add=q=>{const p=document.createElementNS('http://www.w3.org/2000/svg','path');p.setAttribute('d',q);p.setAttribute('pathLength',1);s.append(p)};
add(`M${a+r} ${b}h${c-2*r}a${r} ${r} 0 0 1 ${r} ${r}v${d-2*r}a${r} ${r} 0 0 1 ${-r} ${r}h${-(c-2*r)}a${r} ${r} 0 0 1 ${-r} ${-r}v${-(d-2*r)}a${r} ${r} 0 0 1 ${r} ${-r}z`);
if(m.number!=null){const n=document.createElement('div');n.className='n';n.textContent=m.number;n.style.cssText=`left:${a-16}px;top:${b-18}px`;document.body.append(n)}
const down=b+d+130<H,cx=x+w/2,side=cx<W/2?1:-1,ty=down?b+d+7:b-7,k=down?1:-1,fx=cx+side*62,fy=ty+k*64;add(`M${fx} ${fy}Q${cx+side*8} ${fy-k*8} ${cx} ${ty+k*3}`);add(`M${cx-11} ${ty+k*16}L${cx} ${ty+k*2}L${cx+13} ${ty+k*13}`);
if(m.text){const t=document.createElement('div');t.className='w';t.dir='auto';t.textContent=m.text;document.body.append(t);const z=t.getBoundingClientRect();t.style.left=Math.max(10,Math.min(W-z.width-10,side>0?fx+8:fx-8-z.width))+'px';t.style.top=Math.max(10,Math.min(H-z.height-10,fy-z.height/2+k*8))+'px'}}}
async function load(){const r=await window.__TAURI__.core.invoke('marks');ms=r.all;X=r.x;Y=r.y;clearTimeout(off);if(ms.length)off=setTimeout(()=>{ms=[];draw()},Math.max(1,Math.max(...ms.map(m=>m.until))-Date.now()/1000)*1000);draw()}
listen('marks',load);load();
