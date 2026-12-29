const {listen}=window.__TAURI__.event,b=document.body,p=document.getElementById('p');let off,blink;
const look=(x,y)=>p.style.transform=`translate(${x}px,${y}px)`;
const shut=()=>{b.classList.add('shut');setTimeout(()=>b.classList.remove('shut'),110)};
const wake=()=>{clearTimeout(off);b.classList.add('on');clearInterval(blink);blink=setInterval(shut,3100)};
listen('wake',wake);listen('rest',()=>{off=setTimeout(()=>{b.classList.remove('on');clearInterval(blink)},1400);look(0,0)});
listen('seen',({payload:[x,y]})=>{wake();const w=screen.width*devicePixelRatio,h=screen.height*devicePixelRatio;look(Math.max(-1,Math.min(1,(x-w/2)/(w/2)))*7,Math.min(1,y/h)*4.5);b.classList.remove('hit');void b.offsetWidth;b.classList.add('hit')});
wake();
