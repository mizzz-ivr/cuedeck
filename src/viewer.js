'use strict'
const $=id=>document.getElementById(id), v=$('v'), list=$('list'), rail=$('rail')
const node=(tag,text)=>{const e=document.createElement(tag);if(text!=null)e.textContent=text;return e}
const say=t=>$('feedback').textContent=t
const names={hype:'盛り上がり',kill:'キル',headshot:'ヘッドショット',death:'デス',assist:'アシスト',mark:'マーク',match_start:'試合開始',match_end:'試合終了',spike_defused:'スパイク解除',spike_detonated:'スパイク爆発',dungeon_start:'秘境開始',dungeon_end:'秘境終了',battle_end:'戦闘終了',round_start:'ラウンド開始',round_end:'ラウンド終了',victory:'勝利',clutch:'クラッチ',goal:'ゴール',save:'セーブ',knockdown:'ノックダウン'}
const colors={hype:'#ce94ff',kill:'#65f4c1',headshot:'#65f4c1',death:'#ff737d',assist:'#91afff',mark:'#ffce68'}
const fmt=n=>(n>=3600?String(Math.floor(n/3600)).padStart(2,'0')+':':'')+new Date(Math.max(0,Number.isFinite(n)?n:0)*1000).toISOString().slice(14,19)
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
  if(msg.ready){ready=true;version=msg.version;startupUpdate();$('currentVersion').textContent='CueDeck v'+version;canCut=msg.ffmpeg;$('info').textContent='●  ローカル接続中';if(cur){schedule();probeEditor()}return}
  const p=requests.get(msg.id);if(!p)return
  requests.delete(msg.id);if(msg.error)p.reject(Error(msg.error));else p.resolve(msg.result)
 }
 ws.onclose=()=>{ready=false;$('rulesOpen').textContent='ゲーム設定';$('nowReason').textContent='接続終了。Streamlabs の録画状態を確認してください。';$('info').textContent='再生のみ';for(const p of requests.values())p.reject(Error('接続終了'));requests.clear()}
}
const src=f=>f.name.split('/').map(encodeURIComponent).join('/')
const day=f=>new Date(f.t||f.end)
function bounds(f,d){
 const len=d||f.duration||(f.clip?1800:Math.min(86400,Math.max(0,(f.end-f.t)/1000)))
 const t=f.clip?f.t-len*1000:f.t
 return [t,t+len*1000]
}
function title(f){
 const seen=[...new Set(sessions(f).map(x=>x[2]))];if(seen.length)return seen.join(' / ')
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
 for(const t of [...new Set(db.files.flatMap(f=>f.title.split(' / ')))].sort())g.add(new Option(t,t))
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
 const rows=db.files.filter(f=>(!favOnly||meta(f).star)&&(!g||f.title.split(' / ').includes(g))&&(!d||day(f)>=date)&&(f.title+' '+f.name+' '+(meta(f).tags||'')).toLowerCase().includes(q))
 $('total').textContent=rows.length+' 件';l.replaceChildren()
 for(const f of rows){
 const b=node('button'),pic=node('video'),body=node('div')
 pic.muted=true;pic.preload='metadata';pic.dataset.src=src(f);observer.observe(pic)
 b.title=f.name;b.classList.toggle('active',cur?.name===f.name&&!blobUrl);body.className='grow'
 body.append(node('b',(meta(f).star?'★ ':'')+f.title),node('small',f.name.split('/').pop()),node('small',day(f).toLocaleDateString('ja-JP')+' · '+Math.round(f.size/1048576)+' MB'))
 if(meta(f).tags)body.append(node('small',meta(f).tags));b.append(pic,body);b.onclick=()=>load(f);l.append(b)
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
 $('a').value=Math.max(0,t-10).toFixed(2);$('b').value=Math.min(duration(),t+5).toFixed(2)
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
 if(cur?.inUse){state.textContent='使用中：録画終了後に一覧を更新してください';return} if(!ready||!canCut){state.textContent=ready?'FFmpeg が必要です':'ローカル接続待ち';return}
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
 const [a,b]=cur?bounds(cur,duration()):[0,0]
 const marks=cur?.t?db.events.filter(([t])=>t>=a&&t<=b).map(([t,k])=>[(t-a)/1000,k]):[]
 events=marks.concat(localMarks(),peaks.filter(x=>x[1]>=+$('level').value).map(x=>[x[0],'hype'])).filter(([t,k])=>filter==='all'||k===filter||filter==='kill'&&k==='headshot'||filter==='other'&&!['kill','headshot','death','mark','hype'].includes(k)).sort((x,y)=>x[0]-y[0])
 $('count').textContent=events.length+' 件';$('save').disabled=!events.length
 if(!events.length)list.append(node('small','表示できるイベントはありません。M キーでマークを追加できます。'))
 events.forEach(([t,k],i)=>{
 const item=node('button'),dot=node('button'),color=colors[k]||'#bcadff'
 item.className='event';item.append(node('time',fmt(t)),node('i',({death:'▼',mark:'◆',kill:'◎',headshot:'◎'})[k]||'●'),node('span',names[k]||k))
 item.style.setProperty('--color',color);item.onclick=()=>go(i);list.append(item)
 dot.className='dot';dot.title=fmt(t)+' '+(names[k]||k);dot.style.setProperty('--color',color);dot.style.left=Math.min(100,t/(duration()||1)*100)+'%';dot.onclick=e=>{e.stopPropagation();go(i)};rail.append(dot)
 })
}
for(const [id,name] of Object.entries({all:'全て',kill:'キル',death:'デス',mark:'マーク',hype:'歓声',other:'他'})){
 const b=node('button',name);if(id===filter)b.className='selected'
 b.onclick=()=>{filter=id;for(const x of $('filters').children)x.classList.toggle('selected',x===b);paint()};$('filters').append(b)
}
function load(f,file){
 if(blobUrl)URL.revokeObjectURL(blobUrl)
 cur=f;pendingSeek=null;star();band();soundPlan=plans.get(key())||{audio:"all"};audioLabel();until=0;blobUrl=file?URL.createObjectURL(file):null;schedule()
 $('empty').hidden=true;$('path').textContent=f.name;$('resolution').textContent=''
 v.src=blobUrl||src(f);resetEditor();v.playbackRate=parseFloat($('speed').value)
 say(file?'単体再生中。書き出すには録画フォルダーから開いてください。':'')
 $('filters').firstChild.click();library()
}
v.onerror=()=>say('この形式は再生できません。H.264 / AAC の MP4 をお試しください。')
v.onloadedmetadata=()=>{
 v.ontimeupdate()
 $('resolution').textContent=v.videoWidth+' × '+v.videoHeight
 if(Number.isFinite(v.duration))cur.duration=v.duration
 band();currentTitle();if(pendingSeek!=null){v.currentTime=pendingSeek;pendingSeek=null;play()}
 $('a').value=0;$('b').value=Math.min(30,duration()||30).toFixed(2);paint();syncPosition()
}
v.ontimeupdate=()=>{syncPosition();
 currentTitle()
 $('time').textContent=fmt(v.currentTime)+' / '+(Number.isFinite(v.duration)||cur?.exact?'':'約 ')+fmt(duration())
 $('progress').style.width=(duration()?v.currentTime/duration()*100:0)+'%'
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
rail.onclick=e=>{if(Number.isFinite(duration()))v.currentTime=duration()*(e.clientX-rail.getBoundingClientRect().left)/rail.clientWidth}
$('add').onclick=()=>{if(cur&&duration()){localMarks().push([v.currentTime,'mark']);persist();$('filters').firstChild.click()}}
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
 info=data;activeFile=f;silences=structuredClone(soundPlan.silence||[]);showSilences()
 const p=soundPlan
 const keep=p.audio==='mute'?[]:p.keep||data.tracks.map((_,i)=>i)
 $('channels').replaceChildren()
 data.tracks.forEach((t,i)=>{
 const label=node('label'),box=node('input')
 box.type='checkbox';box.value=i;box.checked=keep.includes(i);box.onchange=updateAudio
 const title=t.tags?.title
 label.append(box,node('span','音声 '+(i+1)+(title?'　'+title:'')),node('small',(t.codec_name||'')+' · '+(t.channels||'?')+'ch'))
 const vol=node('input'),sil=node('button','区間消音')
 vol.type='number';vol.min=0;vol.max=200;vol.value=p.gain?.[i]??100;vol.dataset.track=i;vol.setAttribute('aria-label','音声'+(i+1)+'の音量 %')
 sil.type='button';sil.onclick=e=>{e.preventDefault();const r=range();if(r&&silences.length<32){silences.push({id:i,a:r.a,b:r.b});showSilences()}}
 label.append(vol,node('small','%'),sil)
 $('channels').append(label)
 })
 $('layout').value=p.audio==='combine'?'combine':'selected'
 for(const b of $('quick').children){
 const pick=b.dataset.pick
 b.disabled=!!pick&&pick!=='all'&&pick.split(',').some(x=>+x>=data.tracks.length)
 b.onclick=()=>{
 for(const c of $('channels').querySelectorAll('input[type=checkbox]'))c.checked=pick==='all'||pick.split(',').includes(c.value)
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
 const gain={}
 for(const input of $('channels').querySelectorAll('[data-track]')){
 if(input.value===''||!input.checkValidity()){$('mixHint').textContent='音量は0〜200%の整数を指定してください';return}
 gain[input.dataset.track]=+input.value
 }
 snapshot();soundPlan=keep.length?{audio:keep.length>1?$('layout').value:'selected',keep,gain,silence:silences,stamp:info.stamp}:{audio:'mute'}
 plans.set(key(),soundPlan);audioLabel();renderTracks();$('sound').close()
}
function range(){
 const a=+$('a').value,b=+$('b').value
 if(!cur||!(a>=0&&b>a&&b<=duration()+.01&&b-a<=1800)){say('開始・終了を秒数で指定してください。最長30分です。');return}
 return {a,b,name:cur.name,...soundPlan,effects:layers.slice()}
}
$('preview').onclick=()=>{const r=range();if(r){until=r.b;v.currentTime=r.a;play()}}
$('export').onclick=async()=>{
 const r=range();if(!r||writing)return
 if(blobUrl||!ready||!canCut)return say(blobUrl?'録画一覧から動画を選択してください。':!ready?'CueDeck.exe から開いてください。':'FFmpeg が必要です。README を参照してください。')
 writing=true;$('export').disabled=true;say('書き出し中… 完了までこの画面を閉じないでください。')
 try{const path=await rpc('export',r);say('保存しました　'+path);await refresh()}catch(e){say(e.message)}finally{writing=false;$('export').disabled=false}
}
async function refresh(){
 try{db=await rpc('refresh');if(cur&&!blobUrl){const held=cur.inUse;Object.assign(cur,db.files.find(f=>f.name===cur.name)||{});if(held&&!cur.inUse){schedule();probeEditor()}}filters();band();storageView();if(!cur&&db.files.length)load(db.files[0]);else paint()}catch(e){say(e.message)}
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
 if($('desk').open||$('rulesPanel').open||$('sound').open||$('panel').open||e.ctrlKey||e.altKey||e.metaKey||/INPUT|SELECT|VIDEO/.test(e.target.tagName))return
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

const titles={
 'valorant-win64-shipping.exe':'VALORANT','genshinimpact.exe':'原神','client-win64-shipping.exe':'鳴潮','gakumas.exe':'学園アイドルマスター（学マス）','silverpalaceclient-win64-shipping.exe':'白銀の城','starrail.exe':'崩壊：スターレイル','zenlesszonezero.exe':'ゼンレスゾーンゼロ','r5apex.exe':'Apex Legends','r5apex_dx12.exe':'Apex Legends DX12','league of legends.exe':'League of Legends','overwatch.exe':'Overwatch 2','cs2.exe':'Counter-Strike 2','fortniteclient-win64-shipping.exe':'Fortnite','streetfighter6.exe':'ストリートファイター6','tslgame.exe':'PUBG','javaw.exe':'Minecraft Java','umamusume.exe':'ウマ娘'}
const ruleLabels={inherit:'共通設定',manual:'手動のみ',game:'ゲーム起動中',both:'ゲーム＋VC',vc:'VC参加中',either:'ゲームまたはVC',off:'検出対象外'}
let settings,draft,baseGames,gamePage=0,individual=false,activeExe='',armed=false,checking=false
const titleFor=n=>n.toLowerCase()==='gakumas.exe'?'学マス':titles[n.toLowerCase()]||n.slice(0,-4)
const dirtyRules=()=>JSON.stringify(draft)!==JSON.stringify(settings?.config)
const ruleNote=t=>$('ruleNotice').textContent=t
function ruleOptions(el,value,global){
 el.replaceChildren()
 const ids=global?['manual','game']:['inherit','manual','game']
 if(settings.linked)ids.push(...(global?['both','vc','either']:['both']))
 if(!global)ids.push('off')
 for(const id of ids)el.add(new Option(ruleLabels[id],id))
 el.value=value
}
function drawGames(){
 if(!draft)return
 const text=$('findGame').value.trim().toLowerCase(),rows=$('ruleRows')
 rows.replaceChildren()
 const all=[...new Set([...Object.keys(draft.rules),...settings.games])]
 const filtered=all.filter(n=>(!individual||(Object.hasOwn(draft.rules,n)||draft.profiles?.[n]))&&(n+' '+titleFor(n)+' '+(titles[n.toLowerCase()]||'')).toLowerCase().includes(text))
 const weight=n=>n.toLowerCase()===activeExe?0:Object.hasOwn(draft.rules,n)?1:titles[n.toLowerCase()]?2:3
 filtered.sort((a,b)=>weight(a)-weight(b))
 const last=Math.max(0,Math.ceil(filtered.length/20)-1)
 gamePage=Math.min(gamePage,last)
 $('rulePrev').disabled=gamePage===0;$('ruleNext').disabled=gamePage===last
 $('ruleCount').textContent=filtered.length+' 件　'+(gamePage+1)+' / '+(last+1)+' ページ'
 $('onlyRules').classList.toggle('selected',individual)
 for(const exe of filtered.slice(gamePage*20,gamePage*20+20)){
 const row=node('div'),body=node('div',titleFor(exe)+(exe.toLowerCase()===activeExe?' ・検出中':'')),select=node('select')
 row.className='row';body.className='grow';body.append(node('small',exe));select.setAttribute('aria-label',exe)
 ruleOptions(select,draft.rules[exe]||'inherit',false)
 select.onchange=()=>{
 if(select.value==='inherit'&&baseGames.has(exe))delete draft.rules[exe]
 else draft.rules[exe]=select.value
 ruleNote('未保存の変更があります')
 }
 const quality=node('button',draft.profiles?.[exe]?draft.profiles[exe].fps+'fps 設定済':'画質')
 quality.onclick=()=>editQuality(exe)
 row.append(body,quality,select)
 if(!baseGames.has(exe)){
 const remove=node('button','削除');remove.onclick=()=>{delete draft.rules[exe];if(draft.profiles)delete draft.profiles[exe];drawGames();ruleNote('保存すると登録が解除されます')};row.append(remove)
 }
 rows.append(row)
 }
 if(!filtered.length)rows.append(node('p','該当なし。「＋ 追加」でゲーム本体の .exe を登録できます。'))
}
function showDetection(s){
 const name=s.active||'',key=name.toLowerCase()
 if(key!==activeExe){activeExe=key;if($('rulesPanel').open)drawGames()}
 $('nowGame').textContent=s.error?'状態を確認できません':(name?titleFor(name)+' ・ '+name:'ゲーム未検出')
 const parts=[s.enabled===false?'自動開始オフ':s.policy?'適用条件：'+ruleLabels[s.policy]:'',s.owned?(s.manual?'手動録画中':'自動録画中'):s.hold?'自動再開を保留中':'待機中']
 if(settings?.linked)parts.push(s.vc===true?'現在：VC接続中':s.vc===false?'現在：VC未接続':'VC判定待ち',s.buffer?'リプレイ ON':'リプレイ OFF','リプレイ条件：'+({vc:'ゲーム＋VC',either:'ゲームまたはVC',game:'ゲーム',manual:'手動'}[s.replay]||'未確認'))
 else parts.push(armed?'監視中':'監視オフ')
 $('nowReason').textContent=s.error||parts.filter(Boolean).join('　/　')
 $('watch').textContent=armed?'監視を停止':'監視を開始'
 $('rulesOpen').textContent=armed?'● 監視中':'ゲーム設定'
}
async function checkDetection(){
 if(checking||!ready||!settings||(!$('rulesPanel').open&&!armed))return
 checking=true
 try{showDetection(await rpc('watch'))}catch(e){showDetection({error:e.message})}finally{checking=false}
}
setInterval(checkDetection,3000)
$('rulesOpen').onclick=async()=>{
 try{
 settings=await rpc('rules');draft=structuredClone(settings.config);$('autoLine').hidden=!settings.linked;$('autoAllowed').checked=draft.enabled!==false;baseGames=new Set(settings.games)
 $('watch').hidden=settings.linked;$('desktopLine').hidden=!settings.linked;$('desktopChoice').checked=draft.desktop
 ruleOptions($('defaultRule'),draft.mode,true)
 $('ruleHelp').textContent=settings.linked?'個別設定が優先されます。手動のみならVC中も通常録画を自動開始しません。検出対象外は録画とリプレイを停止します。リプレイの開始条件はトレイで別に設定します。':'設定を保存し「監視を開始」を押すと、CueDeck を開いている間、Streamlabs の現在のシーンで自動録画します。ゲーム映像や音声の取り込み先は Streamlabs で設定してください。'
 $('findGame').value='';individual=false;gamePage=0;$('adding').hidden=true;ruleNote('実行ファイル名で判定します')
 drawGames();$('rulesPanel').showModal();checkDetection()
 }catch(e){say(e.message)}
}
$('rulesExit').onclick=()=>{if(!dirtyRules()||confirm('変更を破棄しますか？'))$('rulesPanel').close()}
$('rulesPanel').oncancel=e=>{e.preventDefault();$('rulesExit').click()}
$('defaultRule').onchange=e=>{draft.mode=e.target.value;ruleNote('未保存の変更があります')}
$('autoAllowed').onchange=e=>{draft.enabled=e.target.checked;ruleNote('未保存の変更があります')};$('desktopChoice').onchange=e=>{draft.desktop=e.target.checked;ruleNote('未保存の変更があります')}
$('findGame').oninput=()=>{gamePage=0;drawGames()}
$('onlyRules').onclick=()=>{individual=!individual;gamePage=0;drawGames()}
for(const [id,step] of [['rulePrev',-1],['ruleNext',1]])$(id).onclick=()=>{gamePage+=step;drawGames();$('ruleRows').scrollTop=0}
$('addExe').onclick=()=>{$('adding').hidden=!$('adding').hidden;$('newExe').focus()}
$('exePicker').onchange=e=>{$('newExe').value=e.target.files[0]?.name||'';e.target.value=''}
$('register').onclick=()=>{
 let name=$('newExe').value.trim()
 if(!/^[^\\/:*?"<>|]+\.exe$/i.test(name))return ruleNote('ゲーム本体の .exe 名を入力してください')
 name=[...settings.games,...Object.keys(draft.rules)].find(n=>n.toLowerCase()===name.toLowerCase())||name
 if(!baseGames.has(name)&&!draft.rules[name])draft.rules[name]='manual'
 $('newExe').value='';$('findGame').value=name;$('adding').hidden=true;individual=false;gamePage=0;drawGames();ruleNote('条件を選んで保存してください')
}
$('saveRules').onclick=async()=>{
 if(!dirtyRules())return ruleNote('設定は保存済みです')
 if(!confirm('現在のゲームにもすぐ適用されます。自動録画が開始・停止する場合があります。保存しますか？'))return
 try{
 const saved=await rpc('saveRules',{config:draft,before:settings.config})
 settings.config=saved;draft=structuredClone(saved);drawGames();ruleNote('保存しました');checkDetection()
 }catch(e){ruleNote(e.message)}
}
$('watch').onclick=async()=>{
 if(!armed&&dirtyRules())return ruleNote('先に保存してください')
 if(!armed&&!confirm('Streamlabs の現在のシーンを録画します。映り込みと音声の設定を確認しましたか？'))return
 try{const s=await rpc('watch',{enabled:!armed});armed=s.armed;showDetection(s)}catch(e){ruleNote(e.message)}
}

let favOnly=false, queue=[],pendingSeek=null,version='',silences=[]
const catalogKey=f=>'cue:meta:'+f.name
function meta(f){
 try{return JSON.parse(localStorage.getItem(catalogKey(f))||'{}')||{}}catch{return {}}
}
function remember(f,change){
 try{localStorage.setItem(catalogKey(f),JSON.stringify({...meta(f),...change}));library();star();return true}
 catch{say('ブラウザーに保存できませんでした');return false}
}
function star(){$('favorite').textContent=cur&&meta(cur).star?'★':'☆'}
$('favorite').onclick=()=>{if(cur&&!blobUrl)remember(cur,{star:!meta(cur).star})}
$('onlyFav').onclick=()=>{favOnly=!favOnly;$('onlyFav').classList.toggle('selected',favOnly);library()}
$('setTags').onclick=()=>{if(cur&&remember(cur,{tags:$('tagText').value.trim()}))notice('保存しました')}
const notice=text=>$('deskMsg').textContent=text
const stampText=t=>new Date(t).toLocaleString('ja-JP',{hour12:false})
const sessions=f=>(f?.sessions||[]).map(([a,b,n,est])=>[a,b,titleFor(n),est])
function skipTo(f,seconds){
 $('desk').close()
 if(cur?.name===f.name&&!blobUrl&&v.readyState){v.currentTime=seconds;play()}
 else{load(f);pendingSeek=seconds}
}
function band(){
 const el=$('gameBand');el.replaceChildren()
 const seg=sessions(cur);el.hidden=false;el.textContent=seg.length?"":"　未判定"
 if(!seg.length||!duration())return
 const [start,end]=bounds(cur,duration())
 for(const [a,b,n,est] of seg){
 const x=Math.max(start,a),y=Math.min(b,end);if(y<=x)continue
 const btn=node('button',n+(est?' · 推定':'')+'　'+fmt((x-start)/1000)+' – '+fmt((y-start)/1000))
 btn.title=fmt((x-start)/1000)+' – '+fmt((y-start)/1000)+' '+btn.textContent
 Object.assign(btn.style,{left:(x-start)*100/(end-start)+'%',width:(y-x)*100/(end-start)+'%',background:'hsl('+([...n].reduce((s,c)=>(s*31+c.codePointAt(0))%360,0))+' 43% 24%)'})
 btn.onclick=()=>{v.currentTime=(x-start)/1000;syncPosition()};el.append(btn)
 }
}
function currentTitle(){
 const t=cur?bounds(cur,duration())[0]+v.currentTime*1000:0
 const s=sessions(cur).find(([a,b])=>a<=t&&t<b)
 $('playingGame').textContent=s?s[2]+(s[3]?' · 推定':''):cur?.game?cur.game+' · 録画名':cur?'区間未判定':''
}
function dayText(date){return [date.getFullYear(),String(date.getMonth()+1).padStart(2,'0'),String(date.getDate()).padStart(2,'0')].join('-')}
function coveredMs(ranges){
 let end=-Infinity,total=0
 for(const [a,b] of ranges.slice().sort((x,y)=>x[0]-y[0])){
 total+=Math.max(0,b-Math.max(a,end));end=Math.max(end,b)
 }
 return total
}
function historyView(){
 const from=$('since').value?+new Date($('since').value+'T00:00:00'):-Infinity
 const to=$('through').value?+new Date($('through').value+'T00:00:00')+86400000:Infinity
 const panel=$('periods');panel.replaceChildren()
 const totals=new Map(),entries=[]
 for(const f of db.files){
 if(f.clip||!f.t||f.name.startsWith('Clips/'))continue
 const end=f.duration?f.t+f.duration*1000:f.end
 if(f.t>=to||end<=from)continue
 for(const [a,b,n,est] of sessions(f)){
 const x=Math.max(a,from,f.t),y=Math.min(b,to,end)
 if(y<=x)continue
 if(!totals.has(n))totals.set(n,[]);totals.get(n).push([x,y])
 entries.push([x,n+'　'+(est?'推定':'検出'),stampText(x)+' 〜 '+stampText(y)+'　'+fmt((y-x)/1000)+(f.name.includes('/')?' ・'+f.name.split('/')[0]:''),f])
 }
 if(!sessions(f).length){
 const points=new Map()
 for(const [t,n] of db.games)if(t>=Math.max(f.t,from)&&t<Math.min(end,to)&&!points.has(n))points.set(n,t)
 for(const [n,t] of points)entries.push([t,n+' ・イベント記録',stampText(t)+'　区間不明',f])
 if(!points.size)entries.push([Math.max(f.t,from),f.game?f.game+' ・録画名':'タイトル未判定',stampText(f.t)+'　'+f.name,f])
 }
 }
 $('summary').textContent=from>=to?'日付を確認してください':Array.from(totals,([n,spans])=>n+' '+fmt(coveredMs(spans)/1000)).join('　 /　 ')||'時間を集計できる区間はありません'
 for(const [t,n,label,f] of entries.sort((a,b)=>b[0]-a[0])){
 const row=node('button');row.className='entry';row.append(node('span',n),node('small',label),node('b','▶'))
 row.onclick=()=>skipTo(f,(t-f.t)/1000);panel.append(row)
 }
}
for(const [id,count] of [['today',1],['week',7],['always',0]])$(id).onclick=()=>{
 const d=new Date();$('through').value=count?dayText(d):'';d.setDate(d.getDate()+1-count);$('since').value=count?dayText(d):'';historyView()
}
$('since').onchange=$('through').onchange=historyView
function reel(){
 const el=$('parts');el.replaceChildren()
 let seconds=0
 queue.forEach((r,i)=>{
 const row=node('div');row.className='entry';seconds+=r.b-r.a
 row.append(node('span',r.name),node('small',fmt(r.a)+' 〜 '+fmt(r.b)))
 for(const [label,dir] of [['↑',-1],['↓',1],['外す',0]]){
 const btn=node('button',label);btn.disabled=i+dir<0||i+dir>=queue.length
 btn.onclick=()=>{if(dir)queue.splice(i+dir,0,queue.splice(i,1)[0]);else queue.splice(i,1);reel()};row.append(btn)
 }
 el.append(row)
 })
 $('reelCount').textContent=queue.length+' 区間　'+fmt(seconds)
 $('join').disabled=writing||queue.length===0||seconds>1800||queue.length>24
}
$('resetReel').onclick=()=>{queue=[];reel()}
$('enqueue').onclick=()=>{
 const r=range();if(!r||blobUrl||queue.length>=24)return notice('録画一覧で区間を指定してください。最大24区間です。')
 queue.push(r);reel();notice('区間を追加しました')
}
$('generate').onclick=()=>{
 if(!cur||blobUrl||!Number.isFinite(duration()))return notice('録画を選択してください')
 if(busy)return notice('音声の解析が完了してから追加してください')
 const pre=+$('lead').value,post=+$('trail').value,what=$('what').value
 if(!(pre>=1&&pre<=60&&post>=1&&post<=60))return notice('前後は各1〜60秒で指定してください')
 const [a,b]=bounds(cur,duration())
 const points=db.events.filter(([t])=>cur.t&&t>=a&&t<=b).map(([t,k])=>[(t-a)/1000,k]).concat(localMarks(),peaks.filter(x=>x[1]>=+$('level').value).map(x=>[x[0],'hype']))
 const spans=[]
 for(const [t,k] of points.sort((x,y)=>x[0]-y[0])){
 if(!['mark','kill','headshot','hype'].includes(k)||what!=='all'&&what!==(k==='headshot'?'kill':k))continue
 const x=Math.max(0,t-pre),y=Math.min(duration(),t+post)
 if(y<=x)continue
 if(spans.length&&spans.at(-1).b>=x)spans.at(-1).b=y
 else spans.push({a:x,b:y,name:cur.name,...soundPlan,effects:layers.slice()})
 }
 const fresh=spans.filter(r=>!queue.some(x=>x.name===r.name&&r.a===x.a&&r.b===x.b)).slice(0,24-queue.length)
 queue.push(...fresh);reel();notice(fresh.length+' 区間を追加しました（最大24区間）')
}
$('join').onclick=async()=>{
 if(writing||!queue.length)return
 writing=true;reel();$('export').disabled=true;notice('結合中… 完了まで CueDeck を閉じないでください')
 try{const path=await rpc('montage',{parts:queue});notice('保存しました　'+path);say('保存しました　'+path);await refresh()}catch(e){notice(e.message)}
 finally{writing=false;reel();$('export').disabled=false}
}
const gib=1024**3
function quota(){try{return +localStorage.getItem('cue:quota')||100}catch{return 100}}
function storageView(){
 const cap=quota(),total=db.files.reduce((a,f)=>a+f.size,0),over=total-cap*gib
 $('quotaButton').textContent='容量 '+(total/gib).toFixed(1)+' / '+cap+' GiB';$('quotaButton').classList.toggle('hot',over>0)
 $('quota').value=cap;$('used').value=Math.min(100,total*100/(cap*gib))
 $('storageInfo').textContent=over>0?'上限を '+(over/gib).toFixed(2)+' GiB 超えています':'上限内です。整理は不要です'
 const el=$('oldFiles');el.replaceChildren()
 if(over<=0)return
 for(const f of db.files.slice().sort((a,b)=>a.end-b.end)){
 if(f.inUse||meta(f).star||f.name.includes('/')||f.name===cur?.name||f.end>Date.now()-3600000||queue.some(x=>x.name===f.name))continue
 const row=node('div'),btn=node('button','ごみ箱へ…');row.className='entry'
 row.append(node('span',f.name),node('small',(f.size/gib).toFixed(2)+' GiB'),btn);el.append(row)
 btn.onclick=async()=>{
 if(writing||meta(f).star||cur?.name===f.name||!confirm(f.name+' をごみ箱へ移動しますか？'))return
 btn.disabled=true
 try{await rpc('recycle',{name:f.name,size:f.size,end:f.end});await refresh();storageView();notice('移動しました')}catch(e){notice(e.message)}finally{btn.disabled=false}
 }
 }
 if(!el.children.length)el.append(node('small','現在、移動できる候補はありません。'))
}
$('saveQuota').onclick=()=>{
 const n=+$('quota').value;if(!Number.isInteger(n)||n<1||n>99999)return notice('1〜99999 GiB の整数を指定してください')
 localStorage.setItem('cue:quota',n);storageView();notice('保存しました')
}
function openDesk(id){
 notice('')
 for(const x of $('desk').querySelectorAll('section'))x.hidden=x.id!==id
 for(const x of $('desk').querySelectorAll('[data-tab]'))x.classList.toggle('selected',x.dataset.tab===id)
 if(id==='past')historyView()
 if(id==='reel')reel()
 if(id==='space')storageView()
 if(id==='meta'){
 $('metaFile').textContent=cur?.name||'録画を選択してください'
 $('tagText').value=cur?meta(cur).tags||'':''
 $('setTags').disabled=!cur||!!blobUrl
 }
 if(!$('desk').open)$('desk').showModal()
}
for(const b of $('desk').querySelectorAll('[data-tab]'))b.onclick=()=>openDesk(b.dataset.tab)
for(const [id,tab] of Object.entries({pastOpen:'past',reelOpen:'reel',quotaButton:'space',tagsOpen:'meta'}))$(id).onclick=()=>openDesk(tab)
$('deskClose').onclick=()=>$('desk').close()
function showSilences(){
 const el=$('silences');el.replaceChildren()
 silences.forEach(({id,a,b},i)=>{
 const btn=node('button','音声 '+(id+1)+'　'+fmt(a)+'〜'+fmt(b)+' ×')
 btn.onclick=()=>{silences.splice(i,1);showSilences()};el.append(btn)
 })
}


function editQuality(exe){
 const q=draft.profiles?.[exe]||{fps:60,cqp:22,kbps:12000}
 $('qualityName').textContent=titleFor(exe)+' ・録画画質'
 $('qualityFps').value=q.fps;$('qualityCqp').value=q.cqp;$('qualityRate').value=q.kbps
 $('qualityBox').showModal()
 $('qualityCancel').onclick=()=>$('qualityBox').close()
 const finish=()=>{$('qualityBox').close();drawGames();ruleNote('「設定を保存」で次回の録画に反映します')}
 $('qualityReset').onclick=()=>{if(draft.profiles)delete draft.profiles[exe];finish()}
 $('qualitySave').onclick=()=>{
 for(const id of ['qualityCqp','qualityRate']){$(id).required=true;if(!$(id).reportValidity())return}
 draft.profiles??={};draft.profiles[exe]={fps:+$('qualityFps').value,cqp:+$('qualityCqp').value,kbps:+$('qualityRate').value};finish()
 }
}
async function checkRelease(auto){
 $('checkUpdates').disabled=true
 if(!auto)notice('GitHub を確認しています…')
 try{
 const r=await rpc('checkUpdates')
 localStorage.setItem('cue:updateDate',dayText(new Date()))
 localStorage.setItem('cue:available',r.version)
 if(r.newer){$('info').textContent='更新あり v'+r.version;$('info').onclick=()=>openDesk('updates')}
 if(!auto)notice(r.newer?'v'+r.version+' が利用可能です':'最新版を使用しています')
 }catch(e){if(!auto)notice(e.message)}
 finally{$('checkUpdates').disabled=false}
}
$('checkUpdates').onclick=()=>checkRelease(false)
$('autoUpdates').onchange=()=>localStorage.setItem('cue:updates',String($('autoUpdates').checked))
function startupUpdate(){
 try{
 $('autoUpdates').checked=localStorage.getItem('cue:updates')==='true'
 if($('autoUpdates').checked&&localStorage.getItem('cue:updateDate')!==dayText(new Date()))setTimeout(()=>checkRelease(true),3000)
 }catch{}
}
