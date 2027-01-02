let layers=[],probe=null,scaleX=1,historyStack=[],drawing=null
const drafts=new Map(),view=$('viewport'),canvas=$('overlay'),ctx=canvas.getContext('2d')
function duration(){
 if(Number.isFinite(v.duration)&&v.duration>0)return v.duration
 if(cur?.duration>0&&Number.isFinite(cur.duration))return cur.duration
 const estimate=cur?.t&&!cur.clip?(cur.end-cur.t)/1000:0
 return Math.max(0,Math.min(86400,estimate||0),v.seekable.length?v.seekable.end(v.seekable.length-1):0)
}
function resetEditor(){
 probe=null;historyStack=[];layers=drafts.get(key())||[];arm(null)
 zoomTo(1);renderTracks();band();probeEditor()
}
async function probeEditor(){
 const f=cur
 if(!ready||!f||blobUrl)return
 try{
 const data=await rpc('audioInfo',{name:f.name})
 if(f!==cur)return
 probe=data
 if(+data.duration>0&&Number.isFinite(+data.duration)){f.duration=+data.duration;f.exact=true}
 band();ticks();renderTracks();syncPosition()
 }catch(e){if(cur===f&&!f.inUse)say(e.message)}
}
function ticks(){
 const r=$('ruler');r.replaceChildren()
 const n=Math.max(2,Math.min(16000,Math.floor(r.clientWidth/98)))
 for(let i=0;i<n;i++){
 const time=duration()*i/n
 const el=node('span',fmt(time)+(duration()/n<1?'.'+String(Math.floor(time*100)%100).padStart(2,'0'):''));el.style.left=100*i/n+'%';r.append(el)
 }
}
function zoomTo(n){
 scaleX=Math.max(1,Math.min(2048,n));$('zoom').textContent=scaleX+'×'
 $('lanes').style.width=scaleX*100+'%';ticks()
 planWave();view.scrollLeft=(v.currentTime/(duration()||1)*scaleX-.5)*view.clientWidth
}
$('fitAll').onclick=()=>zoomTo(1)
$('less').onclick=()=>zoomTo(scaleX/2)
$('more').onclick=()=>zoomTo(scaleX*2)
function syncPosition(){
 const d=duration()||1,a=+$('a').value,b=+$('b').value
 const px=v.currentTime/d*$('lanes').clientWidth
 if(!v.paused&&scaleX>1&&(px>view.scrollLeft+view.clientWidth||px<view.scrollLeft-1))view.scrollLeft=Math.max(0,px-30)
 $('needle').style.left=100*v.currentTime/d+'%'
 $('region').style.left=100*a/d+'%';$('region').style.width=100*Math.max(0,b-a)/d+'%'
 $('rangeText').textContent=fmt(a)+' – '+fmt(b)+'  /  '+(b>a?(b-a).toFixed(1)+' 秒':'IN・OUT を確認')+(b-a>1800?'（上限30分）':'')
 if(layers.length)draw()
}
for(const id of ['a','b','in','out'])$(id).addEventListener(id.length===1?'input':'click',syncPosition)
v.addEventListener('loadedmetadata',ticks)
v.ondurationchange=()=>{if(cur){ticks();band();syncPosition()}}
$('selectGame').onclick=()=>{
 if(!cur)return
 const start=bounds(cur,duration())[0],t=start+1000*v.currentTime
 const s=sessions(cur).find(([a,b])=>a<=t&&t<b)
 if(!s)return say('再生位置にゲーム履歴がありません')
 setRange(Math.max(0,(s[0]-start)/1000),Math.min(duration(),(s[1]-start)/1000))
}
function setRange(a,b){
 $('a').value=a.toFixed(2);$('b').value=b.toFixed(2);syncPosition()
}
function drag(el,move,done){
 el.onpointerdown=e=>{
 if(e.button!==0||!cur||!duration())return
 e.preventDefault();el.setPointerCapture(e.pointerId)
 const box=el.getBoundingClientRect(),unit=x=>Math.min(1,Math.max(0,x))
 const pos=p=>[unit((p.clientX-box.left)/box.width),unit((p.clientY-box.top)/box.height)]
 const [x,y]=pos(e)
 function rect(p){
 const [u,z]=pos(p)
 return {x:Math.min(x,u),y:Math.min(y,z),w:Math.abs(u-x),h:Math.abs(z-y)}
 }
 el.onpointermove=p=>move(rect(p))
 el.onpointercancel=()=>{el.onpointermove=el.onpointerup=null;draw();syncPosition()}
 el.onpointerup=p=>{el.onpointermove=el.onpointerup=null;done(rect(p))}
 }
}
function seekRect(r){v.currentTime=duration()*r.x;syncPosition()}
$('ruler').onclick=e=>seekRect({x:(e.clientX-$('ruler').getBoundingClientRect().left)/$('ruler').clientWidth})
const toRange=r=>[duration()*r.x,duration()*(r.x+r.w)]
drag($('selection'),r=>setRange(...toRange(r)),r=>{
 const [a,b]=toRange(r)
 setRange(a,b-a<.1?Math.min(duration(),a+30):b);seekRect(r)
})
function snapshot(){
 historyStack.push(structuredClone({layers,soundPlan}))
 if(historyStack.length>50)historyStack.shift()
}
function commitEdit(){
 drafts.set(key(),layers);plans.set(key(),soundPlan);audioLabel();renderTracks();draw()
}
$('undo').onclick=()=>{
 const old=historyStack.pop();if(!old)return
 layers=old.layers;soundPlan=old.soundPlan;commitEdit()
}
$('expand').onclick=()=>{
 $('editTools').hidden=!$('editTools').hidden
 $('expand').classList.toggle('selected',!$('editTools').hidden)
 if($('editTools').hidden){arm(null);zoomTo(1)}else if(duration()/scaleX>180)$('waveZoom').click()
 renderTracks()
}
$('storePart').onclick=()=>{
 const n=queue.length;$('enqueue').click()
 if(queue.length>n)say('連結用に追加しました。「ハイライト」で順番を変更して書き出せます。')
}
function selectedIds(){
 return soundPlan.audio==='mute'?[]:soundPlan.keep||probe.tracks.map((_,i)=>i)
}
function changeAudio(keep,silence=soundPlan.silence||[],combine=true){
 if(!probe||!cur)return
 if(soundPlan.stamp&&soundPlan.stamp!==probe.stamp)return say('録画が更新されました。音声を選択し直してください')
 if(silence.length>32)return say('部分消音は32区間までです')
 snapshot()
 soundPlan={audio:!keep.length?'mute':keep.length>1&&combine?'combine':'selected',stamp:probe.stamp,keep,gain:soundPlan.gain||{},silence}
 commitEdit()
 say(keep.includes(0)&&probe.tracks.length>1?'①が全体ミックスなら、消した声が残ります。①もオフにしてください。':'音声編集は書き出しに反映されます。通常再生は原音です。')
}
$('soloMix').onclick=()=>{if(probe?.tracks.length>1)changeAudio(selectedIds().filter(i=>i!==0))}
function renderTracks(){
 const labels=$('labels'),rows=$('lanesAudio'),badges=$('badges')
 labels.replaceChildren();rows.replaceChildren();badges.replaceChildren()
 $('undo').disabled=!historyStack.length
 badges.hidden=!layers.length
 layers.forEach((l,i)=>{
 const b=node('button',(l.kind==='mosaic'?'モザイク':l.kind)+'  '+fmt(l.a)+'–'+fmt(l.b)+'  ×')
 b.title='この効果を外す';b.onclick=()=>{snapshot();layers=layers.filter(x=>x!==l);commitEdit()};badges.append(b)
 })
 if($('editTools').hidden)return
 if(!probe?.tracks.length){rows.textContent='音声情報なし';return}
 const ids=selectedIds()
 probe.tracks.forEach((t,i)=>{
 const on=ids.includes(i),label=t.tags?.title||(['Mix','ゲーム','通話','マイク'][i]||'音声')
 const b=node('button',(on?'● ':'× ')+(i+1)+' '+(t.tags?.title?'':'仮 ')+label)
 b.title='消音切替 ・ '+label+(t.tags?.title?'':'（標準構成の仮名）')
 b.classList.toggle('selected',on)
 b.onclick=()=>changeAudio(on?ids.filter(j=>j!==i):[...ids,i].sort((a,b)=>a-b))
 labels.append(b)
 const row=node('div')
 row.className='soundRow'+(on?'':' off')
 const mark=(a,b)=>{
 const m=node('i');m.style.left=100*a/duration()+'%';m.style.width=100*(b-a)/duration()+'%';row.append(m);return m
 }
 for(const s of soundPlan.silence||[])if(s.id===i){
 const m=mark(s.a,s.b);m.title=fmt(s.a)+' – '+fmt(s.b)+' ・ クリックで解除'
 m.onpointerdown=e=>e.stopPropagation()
 m.onclick=()=>changeAudio(ids,soundPlan.silence.filter(x=>x!==s))
 }
 let tmp
 if(on)drag(row,r=>{tmp?.remove();tmp=mark(...toRange(r))},r=>{
 tmp?.remove();const [a,b]=toRange(r)
 if(b-a<.05)seekRect(r);else changeAudio(ids,[...(soundPlan.silence||[]),{id:i,a,b}])
 })
 rows.append(row);planWave()
 })
}
function fitCanvas(){
 if(!v.videoWidth)return
 const scale=Math.min(v.clientWidth/v.videoWidth,v.clientHeight/v.videoHeight)
 canvas.width=Math.round(v.videoWidth*scale);canvas.height=Math.round(v.videoHeight*scale)
 canvas.style.left=(v.clientWidth-canvas.width)/2+'px';canvas.style.top=(v.clientHeight-canvas.height)/2+'px'
 draw()
}
const tiny=document.createElement('canvas')
function draw(rect){
 const W=canvas.width,H=canvas.height
 ctx.clearRect(0,0,W,H)
 for(const l of layers){
 if(v.currentTime<l.a||v.currentTime>l.b||v.readyState<2)continue
 const x=l.x*W,y=l.y*H,w=l.w*W,h=l.h*H
 if(l.kind==='mosaic'){
 tiny.width=Math.max(1,Math.ceil(v.videoWidth*l.w/24));tiny.height=Math.max(1,Math.ceil(v.videoHeight*l.h/24))
 tiny.getContext('2d').drawImage(v,l.x*v.videoWidth,l.y*v.videoHeight,l.w*v.videoWidth,l.h*v.videoHeight,0,0,tiny.width,tiny.height)
 ctx.imageSmoothingEnabled=false;ctx.drawImage(tiny,x,y,w,h)
 }else{
 ctx.fillStyle='#61efbf';ctx.fillRect(x,y,w,h);ctx.fillStyle='#101822';ctx.textAlign='center';ctx.textBaseline='middle'
 ctx.font='bold '+Math.min(.75*h,w/(l.kind.length+.5))+'px Arial';ctx.fillText(l.kind,x+w/2,y+h/2)
 }
 }
 if(rect){ctx.strokeStyle='#61efbf';ctx.lineWidth=2;ctx.strokeRect(rect.x*W,rect.y*H,rect.w*W,rect.h*H)}
}
function arm(kind){
 drawing=kind;canvas.classList.toggle('drawing',!!kind)
 if(!kind)return
 const r=range()
 if(!r||!v.videoWidth){arm(null);return}
 v.pause();if(v.currentTime<r.a||v.currentTime>=r.b)v.currentTime=r.a
 fitCanvas();say('映像上でドラッグして位置と大きさを指定 ・ Esc でキャンセル')
}
$('pixel').onclick=()=>arm('mosaic')
$('stick').onclick=()=>arm($('decal').value)
window.addEventListener('keydown',e=>{if(e.key==='Escape')arm(null)})
drag(canvas,draw,r=>{
 const kind=drawing;arm(null);draw()
 if(!kind||r.w<.01||r.h<.01||layers.length>=12)return say('縦横1%以上の範囲で、最大12個まで指定できます')
 const span=range();if(!span)return
 snapshot();layers=[...layers,{...r,kind,a:span.a,b:span.b}];commitEdit()
 say('効果を追加しました。表示は目安です。共有前に書き出した動画を確認してください。')
})
v.addEventListener('loadeddata',fitCanvas)
v.addEventListener('seeked',()=>draw())
new ResizeObserver(()=>{fitCanvas();ticks()}).observe($('stage'))
let framePending=false
if(v.requestVideoFrameCallback)v.addEventListener('play',function update(){
 if(framePending)return
 if(layers.length)draw()
 if(!v.paused){framePending=true;v.requestVideoFrameCallback(()=>{framePending=false;update()})}
})
$('trash').onclick=async()=>{
 const f=cur
 if(!f||blobUrl||f.name.includes('/')&&!f.name.startsWith('Clips/'))return say('録画フォルダーまたは Clips の動画を選択してください')
 if(writing||f.inUse||meta(f).star||queue.some(r=>r.name===f.name))return say('使用中・お気に入り・連結待ちの録画は保護されています')
 if(!confirm(f.name+'\nこの録画をごみ箱へ移しますか？ Windows の確認画面が続きます。'))return
 $('trash').disabled=true;v.pause()
 try{
 await rpc('recycle',{name:f.name,size:f.size,end:f.end,direct:true})
 if(f===cur){cur=null;v.removeAttribute('src');v.load();$('path').textContent='録画を選択';$('empty').hidden=false;layers=[];probe=null;renderTracks();draw()}
 await refresh();library();say('ごみ箱へ移動しました')
 }catch(e){say(e.message)}finally{$('trash').disabled=false}
}
let waveTimer,waveId=0
const waveCache=new Map()
function planWave(){
 clearTimeout(waveTimer)
 const id=++waveId
 waveTimer=setTimeout(()=>fillWave(id),220)
}
async function fillWave(id){
 const d=duration(),width=view.clientWidth
 if(!cur||!probe||!width||!d||$('editTools').hidden)return
 const length=d/scaleX,start=d*view.scrollLeft/$('lanes').clientWidth
 const rows=[...$('lanesAudio').children]
 for(const [track,row] of rows.entries()){
 if(id!==waveId)return
 row.querySelectorAll('canvas,span').forEach(x=>x.remove())
 const note=node('span',length>180?'「波形を拡大」で表示':'波形を読み込み中…')
 note.style.position='absolute';note.style.left=(view.scrollLeft+10)+'px';row.append(note)
 if(length>180)continue
 const cacheKey=JSON.stringify([cur.name,probe.stamp,track,start,length])
 try{
 const peaks=waveCache.get(cacheKey)||await rpc('waveform',{name:cur.name,track,start,length})
 if(id!==waveId)return
 if(waveCache.size>=48)waveCache.delete(waveCache.keys().next().value)
 waveCache.set(cacheKey,peaks)
 const c=node('canvas');c.width=peaks.length;c.height=64
 Object.assign(c.style,{position:'absolute',left:view.scrollLeft+'px',width:width+'px',height:'100%',pointerEvents:'none'})
 const g=c.getContext('2d')
 g.fillStyle=['#7de2ff','#71f1c3','#caacff','#ffc080'][track%4]
 peaks.forEach((p,i)=>{const h=Math.max(.55,31*Math.sqrt(p/32768));g.fillRect(i,32-h,1,2*h)})
 note.remove();row.prepend(c)
 }catch(e){note.textContent=e.message}
 }
}
$('waveZoom').onclick=()=>zoomTo(2**Math.ceil(Math.log2(Math.max(1,duration()/90))))
view.addEventListener('scroll',planWave)
new ResizeObserver(planWave).observe(view)
filters();if(db.files.length)load(db.files[0]);else paint();storageView()
