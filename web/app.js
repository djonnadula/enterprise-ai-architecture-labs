'use strict';
const byId = name => document.getElementById(name);
const safe = x => String(x).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;');
const hh = t => t.slice(11,16);
const labels = {missing:'Incomplete', on_time:'On time',late:'Late',unverified:'Unverified'};
const titles = {KEEP:'Keep the team',WAIT:'Wait for evidence',RELEASE:'Release the team'};
const testCases = ['recovered','delayed','replayed'];
const states = DATA.scenarios;
let scenario='recovered', selection='P-104', service='label-service', trialCase='replayed';
function picks(el,keys,names,active,field){
  byId(el).innerHTML=keys.map((k,i)=>'<button data-'+field+'="'+safe(k)+'" aria-pressed="'+(active===k)+'"><em>0'+(i+1)+'</em>'+safe(names[i])+'</button>').join('');
}
function pill(s){return '<span class="pill '+safe(s.toLowerCase())+'">'+safe(labels[s]||s)+'</span>'}
function showView(page){
  if(!['desk','map','experiment'].includes(page))page='desk';
  document.querySelectorAll('main>section').forEach(el=>{el.hidden=el.id!==page});
  document.querySelectorAll('[data-page]').forEach(b=>b.setAttribute('aria-pressed',String(page===b.dataset.page)));
  window.scrollTo(0,0)
}
function metric(label,n,total,alert){
  return '<div class="metric '+(alert?'warn':'')+'"><label>'+label+'</label><strong>'+(n===null?'—':n)+(total&&n!==null?'<small> / '+total+'</small>':'')+'</strong></div>';
}
function table(headers,rows){
  return '<table><thead><tr>'+headers.map(x=>'<th>'+x+'</th>').join('')+'</tr></thead><tbody>'+
    rows.map(row=>'<tr>'+row.map(x=>'<td>'+x+'</td>').join('')+'</tr>').join('')+'</tbody></table>';
}
function drawDesk(){
  const c=DATA.cases[scenario],r=c.result;
  picks('picks',states,states.map(k=>DATA.cases[k].title),scenario,'snap');
  byId('situation').innerHTML='<div class="decision '+r.decision.toLowerCase()+'"><div><small>Recommendation</small><h2>'+titles[r.decision]+'</h2></div><div class="summary"><b>'+safe(r.action)+'</b><p>'+safe(c.detail)+'</p></div><div class="stamp"><b>'+hh(r.at)+' UTC</b><span>Feed through '+hh(r.through)+'</span></div></div>';
  byId('stats').innerHTML=metric('Services healthy',r.healthy,r.services,r.healthy<r.services)+metric('Receipt messages',r.observed)+metric('Distinct parcels',r.unique,r.expected,r.unique<r.expected)+metric('Orders complete',r.complete,r.total,r.complete<r.total)+metric('Orders on time',r.on_time,r.total,r.on_time<r.total);
  byId('mid').textContent=r.manifest_id+' · '+r.batch;
  byId('orders').innerHTML=r.orders.map(o=>'<button data-order="'+safe(o.id)+'" class="order" aria-pressed="'+(selection===o.id)+'"><span>'+safe(o.id)+'</span><span>'+safe(o.customer)+'</span><span>'+o.receipts.length+' / '+o.parcels.length+'</span>'+pill(o.status)+'</button>').join('');
  const selected=r.orders.find(o=>o.id===selection);
  const pieces=selected.parcels.map(p=>{
    const event=selected.receipts.find(e=>e.parcel===p);
    const repeat=event&&r.duplicates.includes(event.id);
    return '<div class="piece"><div class="line"><b class="mono">'+safe(p)+'</b><span class="mono">'+(event?safe(event.id):'—')+'</span></div><p>'+
      (event?'Carrier scan at '+hh(event.time)+' UTC'+(repeat?' · Duplicate ignored':''):'No carrier receipt in this snapshot')+'</p></div>';
  }).join('');
  const note=r.problems.length?r.problems.join(' '):selected.status==='missing'?'A printed label cannot establish custody. Dispatch operations must verify the missing parcel.':selected.status==='late'?(selected.owner?selected.owner.id+' · '+selected.owner.owner+' accepted the late case at '+hh(selected.owner.time)+' UTC. The missed deadline still counts.':'The parcel arrived late. Keep the backup crew until Customer care takes the case.'):'The carrier accepted every parcel on this order by the deadline.';
  byId('focus').innerHTML='<div class="sub">Selected order &nbsp; / &nbsp; '+safe(selected.id)+'</div><h2>'+safe(selected.customer)+'</h2><div class="line"><span class="detail">Deadline 16:00 UTC</span>'+pill(selected.status)+'</div>'+pieces+'<div class="clue"><b>What the record proves</b><p>'+safe(note)+'</p></div><div class="detail">Policy &nbsp; '+safe(r.contract)+'<br>Publisher &nbsp; '+safe(r.publisher)+'</div>';
  byId('rawlabel').textContent='Inspect '+r.observed+' carrier messages · repeated receipt '+r.duplicates.join(', ');
  const seen = new Set();
  byId('feed').innerHTML=table(['Receipt','Parcel','Time UTC','Treatment'],c.receipts.map(e=>{
    const repeat=seen.has(e.id);seen.add(e.id);
    return [safe(e.id),safe(e.parcel),hh(e.time),repeat?'Duplicate':'Observed'];
  }));
  byId('step').textContent=scenario==='drift'?'First snapshot →':'Next snapshot →';
}
function drawMap(){
  const items=DATA.services;
  const nodes=DATA.architecture.nodes;
  picks('servicepick',items,items.map(k=>nodes[k][1]),service,'service');
  const d=DATA.dependencies[service],path=d.paths[0];
  const rows=path.map((k,i)=>[nodes[k][0],nodes[k][1]]).concat([['interface',d.interfaces.join(', ')],['event',d.events.join(', ')||'No business event']]);
  byId('trace').innerHTML='<div class="traces"><div class="card baseline"><h2>From promise to evidence</h2>'+
    rows.map(x=>'<div class="track"><span>'+safe(x[0].toUpperCase())+'</span><b>'+safe(x[1])+'</b></div>').join('')+'</div>'+
    '<div class="card baseline"><div class="sub">Service owner</div><h2>'+safe(d.owner.join(', '))+'</h2><p>'+safe(service)+'</p><div class="clue"><b>'+(d.is_custody_source?'Accepted as custody evidence':'Cannot prove carrier custody')+'</b><p>'+(service==='label-service'?'A label can be printed while the parcel is still on the warehouse floor.':service==='case-service'?'An accepted case transfers responsibility for follow-up. It cannot change a handoff time.':d.is_custody_source?'A receipt must identify a parcel on the sealed manifest and come from this source.':'The carrier feed is the source of handoff evidence.')+'</p></div>'+
    '<div class="line"><b>Dispatch operations</b></div><p>'+safe(DATA.architecture.policy.rule)+'</p><div class="line"><b>Performance measure</b></div><p>'+safe(d.metrics.join(', '))+'</p></div></div>';
}
function drawTrial(){
  const index=testCases.indexOf(trialCase);
  picks('casepick',testCases,['Service restored','Feed delayed','Owner confirmed'],trialCase,'case');
  const names=['Retrieved notes','Map and records','Decision service'];
  byId('answers').innerHTML='<div class="answers">'+['notes','graph','contract'].map((mode,i)=>{
    let sentence=DATA.trial[mode][index];
    const decision=sentence.split(' ')[0];
    return '<div class="card"><div class="sub">Context 0'+(i+1)+'</div><h2>'+names[i]+'</h2>'+pill(decision)+'<p>'+safe(sentence)+'</p></div>';
  }).join('')+'</div><div class="clue"><b>Review the explanation, too</b><p>'+
   (index===2?'The graph reader says “No duties remain.” The evidence transfers the case to Mira. It does not establish that she has finished the follow-up.':index===1?'All three readers chose WAIT. Only two could identify the feed cutoff.': 'The top three notes explain the rules but identify no individual parcel. The other two readers could name the order.')+
   '</p></div><details class="raw card"><summary>See the three retrieved notes</summary>'+DATA.cases[trialCase].notes.map(x=>'<div class="piece"><b>'+safe(x.id)+'</b><p>'+safe(x.text)+'</p></div>').join('')+'</details>';
  byId('claims').innerHTML=DATA.cases[trialCase].claims.map(x=>'<div class="claim"><span><b>'+safe(x.statement)+'</b><br>'+safe(x.reason)+'</span>'+pill(x.verdict)+'</div>').join('');
  byId('comparison').innerHTML=table(['Snapshot','Health','Health + count','Contract'],states.map(k=>{
    const c=DATA.cases[k];return [safe(c.title),pill(c.views.health_only),pill(c.views.health_and_counts),pill(c.views.contract)];
  }))+'<p>Health checks all six services. The count rule also requires at least ten messages. WAIT keeps the desk staffed until evidence is trustworthy. The trial used one session per context, with different amounts of evidence. It cannot establish model accuracy.</p>';
}
document.addEventListener('click',function(e){
  const b=e.target.closest('button'); if(!b)return;
  const a=b.dataset;
  if(a.page){location.hash=a.page;showView(a.page);return}
  if(a.snap){scenario=a.snap;drawDesk()}
  if(a.order){selection=a.order;drawDesk();if(innerWidth<781)byId('focus').scrollIntoView({block:'center'})}
  if(a.service){service=a.service;drawMap()}
  if(a.case){trialCase=a.case;drawTrial()}
  if(b.id==='step'){scenario=states[(states.indexOf(scenario)+1)%states.length];drawDesk();window.scrollTo(0,0)}
  if(e.detail===0 && !b.isConnected){
    const key=Object.keys(a)[0];
    const next=document.querySelector('button[data-'+key+'="'+a[key]+'"]');if(next)next.focus();
  }
});
window.addEventListener('hashchange',()=>showView(location.hash.slice(1)));
drawDesk();drawMap();drawTrial();showView(location.hash.slice(1));
