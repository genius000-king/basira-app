const {invoke}=window.__TAURI__.core,{listen}=window.__TAURI__.event,$=q=>document.querySelector(q);
const T={ar:{act:'النقر والكتابة',open:'فتح برنامج',send:'إرسال',delete:'حذف',secret:'كلمة مرور أو دفع',system:'أمر للنظام',y:'سماح',n:'رفض'},en:{act:'Click and type',open:'Open a program',send:'Send',delete:'Delete',secret:'Password or payment',system:'System command',y:'Allow',n:'Deny'}};let q=null,free=0;
async function load(){q=await invoke('asked');if(!q)return;const l=(await invoke('state')).set.lang,t=T[l]||T.ar;document.documentElement.lang=l;document.documentElement.dir=l==='ar'?'rtl':'ltr';$('h1').textContent=`${t[q.kind]||q.kind}؟`.replace('؟',l==='ar'?'؟':'?');$('.x').textContent=(q.who?q.who+': ':'')+q.words;$('#y').textContent=t.y;$('#n').textContent=t.n;free=Date.now()+500;$('#n').focus()}
// the first half second does not count: a click or key meant for the window below must not say yes
const say=yes=>{if(q&&Date.now()>free){invoke('decide',{n:q.n,yes});q=null}};
$('#y').onclick=e=>{if(e.isTrusted)say(true)};$('#n').onclick=()=>say(false);document.onkeydown=e=>{if(e.key==='Escape')say(false)};listen('changed',load);load();
