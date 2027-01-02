'use strict'
const $=id=>document.getElementById(id), v=$('v'), list=$('list'), rail=$('rail')
const node=(tag,text)=>{const e=document.createElement(tag);if(text!=null)e.textContent=text;return e}
const say=t=>$('feedback').textContent=t
const names={hype:'盛り上がり',kill:'キル',headshot:'ヘッドショット',death:'デス',assist:'アシスト',mark:'マーク',match_start:'試合開始',match_end:'試合終了',spike_defused:'スパイク解除',spike_detonated:'スパイク爆発',dungeon_start:'秘境開始',dungeon_end:'秘境終了',battle_end:'戦闘終了',round_start:'ラウンド開始',round_end:'ラウンド終了',victory:'勝利',clutch:'クラッチ',goal:'ゴール',save:'セーブ',knockdown:'ノックダウン'}
const colors={hype:'#ce94ff',kill:'#65f4c1',headshot:'#65f4c1',death:'#ff737d',assist:'#91afff',mark:'#ffce68'}
const fmt=n=>new Date(Math.max(0,Number.isFinite(n)?n:0)*1000).toISOString().slice(n>=3600?11:14,19)
let ws,ready=false,canCut=false,seq=0,cur,blobUrl,events=[],filter='all',selected=-1,until=0,writing=false
const requests=new Map(), extras=new Map()
function rpc(cmd,body={}){
 if(!ready)return Promise.reject(Error('CueDeck.exe から開き直してください'))
 return new Promise((resolve,reject)=>{
  const id=++seq;requests.set(id,{resolve,reject})
  ws.send(JSON.stringify({...body,cmd,id}))
 })
}
const match=location.hash.match(/^#(\d+):([a-f0-9-]+)$/i)
if(match){
 ws=new WebSocket('ws://127.0.0.1:'+match[1])
 ws.onopen=()=>ws.send(match[2])
 ws.onmessage=e=>{
  const msg=JSON.parse(e.data)
  if(msg.ready){ready=true;canCut=msg.ffmpeg;$('info').textContent='●  ローカル接続中';if(cur)schedule();return}
  const p=requests.get(msg.id);if(!p)return
  requests.delete(msg.id);if(msg.error)p.reject(Error(msg.error));else p.resolve(msg.result)
 }
 ws.onclose=()=>{ready=false;$('info').textContent='再生のみ';for(const p of requests.values())p.reject(Error('接続終了'));requests.clear()}
}
const src=f=>f.name.split('/').map(encodeURIComponent).join('/')
const day=f=>new Date(f.t||f.end)
function bounds(f,d){
 const len=d||f.duration||(f.clip?1800:Math.min(86400,Math.max(0,(f.end-f.t)/1000)))
 const t=f.clip?f.t-len*1000:f.t
 return [t,t+len*1000]
}
function title(f){
 if(f.game)return f.game
 if(f.t){
 const [a,b]=bounds(f)
 const tags=[...new Set(db.games.filter(([t])=>t>=a&&t<=b).map(x=>x[1]))]
 if(tags.length)return tags.join(' / ')
 if(db.events.some(([t,k])=>t>=a&&t<=b&&['spike_defused','spike_detonated'].includes(k)))return 'VALORANT'
 }
 return f.name.includes('/')?f.name.split('/')[0]:'未分類'
}
function filters(){
 const g=$('game'),old=g.value;g.replaceChildren(new Option('全ゲーム',''))
 db.files.forEach(f=>f.title=title(f))
 for(const t of [...new Set(db.files.map(f=>f.title))].sort())g.add(new Option(t,t))
 g.value=old;if(g.selectedIndex<0)g.selectedIndex=0
 library()
}
const observer=new IntersectionObserver(entries=>{for(const e of entries)if(e.isIntersecting){
 const video=e.target;video.src=video.dataset.src+'#t=0.5';observer.unobserve(video)
}},{root:$('library')})
function library(){
 observer.disconnect()
 const l=$('library'),q=$('query').value.trim().toLowerCase(),g=$('game').value,d=+$('days').value
 const date=new Date();date.setHours(0,0,0,0);date.setDate(date.getDate()+1-d)
 const rows=db.files.filter(f=>(!g||f.title===g)&&(!d||day(f)>=date)&&(f.title+' '+f.name).toLowerCase().includes(q))
 $('total').textContent=rows.length+' 件';l.replaceChildren()
 for(const f of rows){
 const b=node('button'),pic=node('video'),body=node('div')
 pic.muted=true;pic.preload='metadata';pic.dataset.src=src(f);observer.observe(pic)
 b.title=f.name;b.classList.toggle('active',cur?.name===f.name&&!blobUrl);body.className='grow'
 body.append(node('b',f.title),node('small',f.name.split('/').pop()),node('small',day(f).toLocaleDateString('ja-JP')+' · '+Math.round(f.size/1048576)+' MB'))
 b.append(pic,body);b.onclick=()=>load(f);l.append(b)
 }
 if(!rows.length)l.append(node('p',db.files.length?'該当する録画がありません':'録画が見つかりません。動画を開くか、録画フォルダーを指定してください。'))
}
$('query').oninput=library;$('game').onchange=library;$('days').onchange=library
const key=()=>[cur.name,cur.size,cur.end].join('|')
function localMarks(){
 if(!cur)return []
 const id=key()
 if(!extras.has(id)){
 let saved=[]
 try{saved=JSON.parse(localStorage.getItem('cd:'+id)||'[]').filter(x=>Number.isFinite(x[0])&&x[1]==='mark')}catch{}
 extras.set(id,saved)
 }
 return extras.get(id)
}
function persist(){
 try{localStorage.setItem('cd:'+key(),JSON.stringify(localMarks()))}catch{say('このセッションだけに保存しました。CSVで保存できます。')}
}
function go(i){
 if(!events[i])return
 selected=i;const t=events[i][0]
 until=0;v.currentTime=Math.max(0,t-Number($('pre').value))
 $('a').value=Math.max(0,t-10).toFixed(2);$('b').value=Math.min(v.duration,t+5).toFixed(2)
 for(const [n,e] of Array.from(list.children).entries())e.classList.toggle('active',i===n)
 list.children[i]?.scrollIntoView({block:'nearest'})
 play()
}
let peaks=[],busy=false,timer
const peakId=()=>cur&&!blobUrl&&$('autoPeak').checked?'peak1:'+key()+':'+$('source').value:''
function showPeaks(){
 $('peakState').textContent='候補 '+peaks.filter(x=>x[1]>=+$('level').value).length+' 件 ・ 音量の変化から検出'
 paint()
}
function schedule(){
 clearTimeout(timer)
 peaks=[]
 const id=peakId()
 const state=$('peakState')
 if(!id){state.textContent=blobUrl?'録画一覧から選択してください':'自動解析オフ';return}
 try{
 const p=JSON.parse(localStorage.getItem(id))
 if(Array.isArray(p)){peaks=p.filter(x=>Array.isArray(x)&&Number.isFinite(x[0])&&Number.isFinite(x[1]));showPeaks();return}
 }catch{}
 if(!ready||!canCut){state.textContent=ready?'FFmpeg が必要です':'ローカル接続待ち';return}
 state.textContent=busy?'前の録画の解析待ち':'解析待ち'
 if(busy)return
 timer=setTimeout(async()=>{
 if(id!==peakId())return
 busy=true;state.textContent='音声を解析中…'
 try{
 await rpc('analyze',{source:$('source').value,name:cur.name})
 let r
 do{await new Promise(resolve=>setTimeout(resolve,600));if(id!==peakId()){await rpc('cancelAnalysis');return}r=await rpc('poll')}while(!r)
 try{localStorage.setItem(id,JSON.stringify(r.peaks))}catch{}
 if(id===peakId()){peaks=r.peaks;showPeaks()}
 }catch(e){if(id===peakId())state.textContent=e.message}
 finally{busy=false;if(id!==peakId())schedule()}
 },900)
}
for(const id of ['autoPeak','source','level']){
 const el=$(id)
 try{const old=localStorage.getItem('cd:'+id);if(old!==null){if(id==='autoPeak')el.checked=old==='true';else el.value=old}}catch{}
 el.onchange=()=>{
 try{localStorage.setItem('cd:'+id,id==='autoPeak'?el.checked:el.value)}catch{}
 if(id==='level'&&peakId()&&!busy&&peaks.length)showPeaks()
 else{schedule();paint()}
 }
}
function paint(){
 selected=-1;list.replaceChildren();rail.querySelectorAll('button').forEach(x=>x.remove())
 const [a,b]=cur?bounds(cur,v.duration):[0,0]
 const marks=cur?.t?db.events.filter(([t])=>t>=a&&t<=b).map(([t,k])=>[(t-a)/1000,k]):[]
 events=marks.concat(localMarks(),peaks.filter(x=>x[1]>=+$('level').value).map(x=>[x[0],'hype'])).filter(([t,k])=>filter==='all'||k===filter||filter==='kill'&&k==='headshot'||filter==='other'&&!['kill','headshot','death','mark','hype'].includes(k)).sort((x,y)=>x[0]-y[0])
 $('count').textContent=events.length+' 件';$('save').disabled=!events.length
 if(!events.length)list.append(node('small','表示できるイベントはありません。M キーでマークを追加できます。'))
 events.forEach(([t,k],i)=>{
 const item=node('button'),dot=node('button'),color=colors[k]||'#bcadff'
 item.className='event';item.append(node('time',fmt(t)),node('i',({death:'▼',mark:'◆',kill:'◎',headshot:'◎'})[k]||'●'),node('span',names[k]||k))
 item.style.setProperty('--color',color);item.onclick=()=>go(i);list.append(item)
 dot.className='dot';dot.title=fmt(t)+' '+(names[k]||k);dot.style.setProperty('--color',color);dot.style.left=Math.min(100,t/(v.duration||1)*100)+'%';dot.onclick=e=>{e.stopPropagation();go(i)};rail.append(dot)
 })
}
for(const [id,name] of Object.entries({all:'全て',kill:'キル',death:'デス',mark:'マーク',hype:'歓声',other:'他'})){
 const b=node('button',name);if(id===filter)b.className='selected'
 b.onclick=()=>{filter=id;for(const x of $('filters').children)x.classList.toggle('selected',x===b);paint()};$('filters').append(b)
}
function load(f,file){
 if(blobUrl)URL.revokeObjectURL(blobUrl)
 cur=f;soundPlan=plans.get(key())||{audio:"all"};audioLabel();until=0;blobUrl=file?URL.createObjectURL(file):null;schedule()
 $('empty').hidden=true;$('path').textContent=f.name;$('resolution').textContent=''
 v.src=blobUrl||src(f);v.playbackRate=parseFloat($('speed').value)
 say(file?'単体再生中。書き出すには録画フォルダーから開いてください。':'')
 $('filters').firstChild.click();library()
}
v.onerror=()=>say('この形式は再生できません。H.264 / AAC の MP4 をお試しください。')
v.onloadedmetadata=()=>{
 v.ontimeupdate()
 $('resolution').textContent=v.videoWidth+' × '+v.videoHeight
 if(Number.isFinite(v.duration))cur.duration=v.duration
 $('a').value=0;$('b').value=Math.min(30,v.duration||30).toFixed(2);paint()
}
v.ontimeupdate=()=>{
 $('time').textContent=fmt(v.currentTime)+' / '+fmt(v.duration)
 $('progress').style.width=(v.duration?v.currentTime/v.duration*100:0)+'%'
 if(until&&v.currentTime>=until){v.pause();until=0}
}
function play(){if(cur)v.play().catch(()=>say('再生できません。形式を確認してください。'))}
v.onplay=()=>$('play').textContent='Ⅱ 一時停止';v.onpause=()=>$('play').textContent='▶ 再生'
$('play').onclick=()=>{until=0;if(v.paused)play();else v.pause()}
$('back').onclick=()=>v.currentTime=Math.max(0,v.currentTime-5)
$('ahead').onclick=()=>v.currentTime+=5
$('prev').onclick=()=>go(selected<0?events.findLastIndex(e=>e[0]<v.currentTime):selected-1)
$('next').onclick=()=>go(selected<0?events.findIndex(e=>e[0]>v.currentTime):selected+1)
$('speed').onchange=()=>v.playbackRate=parseFloat($('speed').value)
rail.onclick=e=>{if(Number.isFinite(v.duration))v.currentTime=v.duration*(e.clientX-rail.getBoundingClientRect().left)/rail.clientWidth}
$('add').onclick=()=>{if(cur&&v.duration){localMarks().push([v.currentTime,'mark']);persist();$('filters').firstChild.click()}}
$('in').onclick=()=>$('a').value=v.currentTime.toFixed(2);$('out').onclick=()=>$('b').value=v.currentTime.toFixed(2)
let soundPlan={audio:'all'},info,activeFile
const plans=new Map()
function audioLabel(){
 const p=soundPlan
 $('audio').textContent='音声 ▾ '+({mute:'なし',all:'全トラック',mix:'①のみ'}[p.audio]||((p.audio==='combine'?'合成 ':'')+p.keep?.map(i=>i+1).join('・')))
}
const chosen=()=>Array.from($('channels').querySelectorAll('input:checked'),el=>+el.value)
function updateAudio(){
 const ids=chosen()
 $('layout').disabled=ids.length<2
 $('applyAudio').textContent=ids.length?ids.length+' 本を選択':'無音で決定'
 $('mixHint').textContent=!ids.length?'音声なしで書き出します。':ids.includes(0)&&info.tracks.length>1?'①が全体ミックスの場合、他のトラックを外してもその声が残ります。不要なら①も外してください。':ids.length>1&&$('layout').value==='selected'?'通常のプレイヤーでは先頭の音声だけが再生されることがあります。':''
}
$('audio').onclick=async()=>{
 if(!cur||blobUrl||!ready)return say('CueDeck の録画一覧から動画を選択してください。')
 const f=cur
 try{
 const data=await rpc('audioInfo',{name:f.name})
 if(cur!==f)return
 info=data;activeFile=f
 const p=soundPlan
 const keep=p.audio==='mute'?[]:p.keep||data.tracks.map((_,i)=>i)
 $('channels').replaceChildren()
 data.tracks.forEach((t,i)=>{
 const label=node('label'),box=node('input')
 box.type='checkbox';box.value=i;box.checked=keep.includes(i);box.onchange=updateAudio
 const title=t.tags?.title
 label.append(box,node('span','音声 '+(i+1)+(title?'　'+title:'')),node('small',(t.codec_name||'')+' · '+(t.channels||'?')+'ch'))
 $('channels').append(label)
 })
 $('layout').value=p.audio==='combine'?'combine':'selected'
 for(const b of $('quick').children){
 const pick=b.dataset.pick
 b.disabled=!!pick&&pick!=='all'&&pick.split(',').some(x=>+x>=data.tracks.length)
 b.onclick=()=>{
 for(const c of $('channels').querySelectorAll('input'))c.checked=pick==='all'||pick.split(',').includes(c.value)
 updateAudio()
 }
 }
 updateAudio();$('sound').showModal()
 }catch(e){say(e.message)}
}
$('layout').onchange=updateAudio
$('discard').onclick=()=>$('sound').close()
$('applyAudio').onclick=()=>{
 if(activeFile!==cur)return
 const keep=chosen()
 soundPlan=keep.length?{audio:keep.length>1?$('layout').value:'selected',keep,stamp:info.stamp}:{audio:'mute'}
 plans.set(key(),soundPlan);audioLabel();$('sound').close()
}
function range(){
 const a=+$('a').value,b=+$('b').value
 if(!cur||!(a>=0&&b>a&&b<=v.duration+.01&&b-a<=1800)){say('開始・終了を秒数で指定してください。最長30分です。');return}
 return {a,b,name:cur.name,...soundPlan}
}
$('preview').onclick=()=>{const r=range();if(r){until=r.b;v.currentTime=r.a;play()}}
$('export').onclick=async()=>{
 const r=range();if(!r||writing)return
 if(blobUrl||!ready||!canCut)return say(blobUrl?'録画一覧から動画を選択してください。':!ready?'CueDeck.exe から開いてください。':'FFmpeg が必要です。README を参照してください。')
 writing=true;$('export').disabled=true;say('書き出し中… 完了までこの画面を閉じないでください。')
 try{const path=await rpc('export',r);say('保存しました　'+path);await refresh()}catch(e){say(e.message)}finally{writing=false;$('export').disabled=false}
}
async function refresh(){
 try{db=await rpc('refresh');filters();if(!cur&&db.files.length)load(db.files[0]);else paint()}catch(e){say(e.message)}
}
$('refresh').onclick=refresh
$('save').onclick=()=>{
 const a=node('a');a.href=URL.createObjectURL(new Blob(['\ufeff秒,時刻,イベント\r\n'+events.map(([t,k])=>[t.toFixed(3),fmt(t),names[k]||k].join(',')).join('\r\n')],{type:'text/csv'}))
 a.download='CueDeck.csv';a.click();setTimeout(()=>URL.revokeObjectURL(a.href),1000)
}
function openFile(f){
 if(!f)return
 const m=f.name.match(/^(Clip )?(\d{4}-\d\d-\d\d) (\d\d)-(\d\d)-(\d\d)(?:-(\d{3}))?\./)
 const t=m?Date.parse(m[2]+'T'+m[3]+':'+m[4]+':'+m[5]+'.'+(m[6]||'000')):0
 load({name:f.name,size:f.size,t,end:f.lastModified,clip:!!m?.[1]},f)
}
$('pick').onchange=e=>openFile(e.target.files[0])
window.ondragover=e=>e.preventDefault();window.ondrop=e=>{e.preventDefault();openFile(e.dataTransfer.files[0])}
window.onkeydown=e=>{
 if($('sound').open||$('panel').open||e.ctrlKey||e.altKey||e.metaKey||/INPUT|SELECT|VIDEO/.test(e.target.tagName))return
 const id=({' ':'play',m:'add',i:'in',o:'out','[':'prev',']':'next',arrowleft:'back',arrowright:'ahead'})[e.key.toLowerCase()]
 if(id){e.preventDefault();$(id).click()}
}
let rows=[]
async function studio(){
 for(const id of ['start','stop','apply','liveMark'])$(id).disabled=true
 $('tracks').replaceChildren();$('record').textContent='接続中…'
 try{
 const s=await rpc('studio')
 $('record').textContent='録画　'+s.record+'　 /　配信　'+s.stream
 $('start').disabled=s.record!=='offline'||s.stream!=='offline'
 $('stop').disabled=s.record!=='recording'||s.stream!=='offline'
 $('liveMark').disabled=s.record!=='recording'
 $('apply').disabled=$('start').disabled
 rows=s.sources
 const header=node('tr');for(const x of ['音源',1,2,3,4,5,6])header.append(node('th',x));$('tracks').append(header)
 for(const row of rows){
 const tr=node('tr');tr.append(node('td',row.name+(row.muted?' (MUTE)':'')))
 row.old=row.mask
 for(let i=0;i<6;i++){
 const td=node('td'),c=node('input');c.type='checkbox';c.checked=!!(row.mask&(1<<i));c.setAttribute('aria-label',row.name+' '+(i+1));c.onchange=()=>row.mask^=1<<i;td.append(c);tr.append(td)
 }
 $('tracks').append(tr)
 }
 }catch(e){$('record').textContent=e.message}
}
$('studio').onclick=()=>{$('panel').showModal();$('notify').textContent='';studio()}
$('close').onclick=()=>$('panel').close();$('check').onclick=studio
for(const [id,cmd] of Object.entries({start:'start',stop:'stop',apply:'tracks',liveMark:'mark'})){
 $(id).onclick=async()=>{
 if(cmd!=='mark'&&!confirm(({start:'Streamlabsの現在のシーンで録画を開始しますか？',stop:'実行中の録画を停止しますか？',tracks:'Streamlabs の音声トラック割り当てを変更しますか？'})[cmd]))return
 $(id).disabled=true
 try{$('notify').textContent=await rpc(cmd,{rows})}catch(e){$('notify').textContent=e.message}
 await studio();if(cmd==='stop')await refresh()
 }
}
filters();if(db.files.length)load(db.files[0]);else paint()
