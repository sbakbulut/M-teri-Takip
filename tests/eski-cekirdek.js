/* Rust'a tasinmadan onceki JS cekirdegi (index.html v2.4). Esdegerlik testi icin.
   Calisma ortami: vm baglami; BUGUN ve STATE test tarafindan atanir. */
function looksForeign(raw){
  if(!raw||typeof raw!=="object"||Array.isArray(raw))return false;
  const keys=Object.keys(raw);
  return ["expenses","incomes","incomeEntries","debts","budgets","recurring","savings","budgetProfiles"]
    .some(function(k){return keys.indexOf(k)>=0});
}

/* ---------------- Güvenli Drive protokolü (Para Takip v11.1 ile aynı) ----------------
   Kurallar:
   - Token YALNIZCA istek gövdesinde gider; URL'ye asla eklenmez (?token= yolu kapalı).
   - Sadece POST kullanılır (sunucudaki doGet her zaman method_not_allowed döner).
   - Uzak veri uygulanmadan önce doğrulanır (beyaz liste) ve anlık görüntü alınır.
   ----------------------------------------------------------------------------------- */
const DRIVE_SNAPSHOT_KEY=DRIVE_KEY_PREFIX+"_snapshot";
const DRIVE_MAX_BYTES=1000000;      /* gönderilen veri sınırı: 1 MB */
const DRIVE_MAX_RESPONSE=1200000;   /* yanıt gövdesi sınırı: 1.2 MB */
const DRIVE_REV_EXPECTED="3";
const CUST_STATUS=["new","contacted","appointment","followup","won"];

function driveUrlFor(){
  try{return (localStorage.getItem(DRIVE_KEY_PREFIX+"_url")||"").trim()}catch(e){return""}
}
function driveTokenGet(){
  try{return (localStorage.getItem(DRIVE_KEY_PREFIX+"_token")||"").trim()}catch(e){return""}
}
function driveBody(extra){
  return JSON.stringify(Object.assign({token:driveTokenGet()},extra||{}));
}
async function drivePost(action,extra,timeoutMs){
  const url=driveUrlFor();
  if(!url)throw new Error("url_missing");
  const ctrl=new AbortController();
  const timer=setTimeout(()=>ctrl.abort(),timeoutMs||20000);
  let res;
  try{
    res=await fetch(url,{
      method:"POST",
      headers:{"Content-Type":"text/plain;charset=utf-8"},
      body:driveBody(Object.assign({action:action},extra||{})),
      cache:"no-store",
      signal:ctrl.signal
    });
  }catch(e){
    clearTimeout(timer);
    throw new Error(e.name==="AbortError"?"timeout":"network");
  }
  clearTimeout(timer);
  const text=await res.text();
  if(text.length>DRIVE_MAX_RESPONSE)throw new Error("too_large_response");
  let json;
  try{json=JSON.parse(text)}catch(e){
    console.warn("[drive] non-JSON yanıt (HTTP "+res.status+"):",text.slice(0,200));
    throw new Error("bad_response");
  }
  return json||{};
}

/* ---- Uzak veri doğrulama: tip kontrolü + zorunlu alan + boyut sınırı ----
   Bilinmeyen alanlar KORUNUR (veri kaybı olmasın), ama tipler zorlanır. */
function sStr(v,max){return v==null?"":String(v).slice(0,max)}
function sEnum(v,list,def){return list.indexOf(v)>=0?v:def}
function sDate(v){v=String(v||"");return /^\d{4}-\d{2}-\d{2}$/.test(v)?v:""}
function sNum(v,min,max){const n=Number(v);return isFinite(n)?Math.min(max,Math.max(min,n)):0}
function sanitizeCustomer(c){
  if(!c||typeof c!=="object"||Array.isArray(c))return null;
  const o=Object.assign({},c);
  o.id=sStr(o.id,40).replace(/[^A-Za-z0-9_-]/g,"");
  o.name=sStr(o.name,80).trim();
  if(!o.id||!o.name)return null;
  o.phone=sStr(o.phone,24).replace(/[^0-9+() ]/g,"");
  o.status=sEnum(o.status,CUST_STATUS,"new");
  o.priority=o.priority==="vip"?"vip":"normal";
  o.appointmentDate=sDate(o.appointmentDate);
  o.reminder=sDate(o.reminder);
  o.visitDate=sDate(o.visitDate);
  o.note=sStr(o.note,1000);
  o.sku=sStr(o.sku,120);
  o.advisor=sStr(o.advisor,60);
  o.outreachTotal=sNum(o.outreachTotal,0,100000);
  o.outreachToday=sNum(o.outreachToday,0,100000);
  o.outreachDate=sDate(o.outreachDate);
  o.tags=Array.isArray(o.tags)?o.tags.slice(0,20).map(function(t){return sStr(t,30)}).filter(Boolean):[];
  o.history=Array.isArray(o.history)?o.history.slice(-50).map(function(h){return sStr(h,120)}).filter(Boolean):[];
  return o;
}
function sanitizeTodo(t){
  if(!t||typeof t!=="object"||Array.isArray(t))return null;
  const o=Object.assign({},t);
  o.id=sStr(o.id,40);
  o.text=sStr(o.text,300).trim();
  if(!o.id||!o.text)return null;
  o.customerId=sStr(o.customerId,40);
  o.customerName=sStr(o.customerName,80);
  o.advisor=sStr(o.advisor,60);
  o.dueDate=sDate(o.dueDate);
  o.done=!!o.done;
  o.createdAt=sDate(o.createdAt);
  return o;
}
function sanitizeRemote(raw){
  if(!raw||typeof raw!=="object"||!Array.isArray(raw.customers))return{data:null,dropped:0};
  const customers=[];let dropped=0;
  raw.customers.slice(0,3000).forEach(function(c){const o=sanitizeCustomer(c);if(o)customers.push(o);else dropped++});
  const todos=[];
  if(Array.isArray(raw.todos))raw.todos.slice(0,3000).forEach(function(t){const o=sanitizeTodo(t);if(o)todos.push(o);else dropped++});
  return {data:{customers:customers,todos:todos},dropped:dropped};
}
/* Uzak veri yereli silmeye çalışıyorsa şüphelen (boş / çok küçük) */
function remoteSuspicious(remote,local){
  const rc=(remote&&remote.customers)?remote.customers.length:0;
  const lc=(local&&local.customers)?local.customers.length:0;
  if(rc===0&&lc>0)return"empty_remote";
  if(rc>0&&lc>=10&&rc<lc*0.3)return"tiny_remote";
  return null;
}
function localStateHasData(){return ((STATE.customers||[]).length>0)||((STATE.todos||[]).length>0)}
var todayFn=()=>{const d=new Date();return `${d.getFullYear()}-${String(d.getMonth()+1).padStart(2,'0')}-${String(d.getDate()).padStart(2,'0')}`};
var today=function(){return BUGUN};
var addDays=(n,base=today())=>{const d=new Date(base+'T00:00:00');d.setDate(d.getDate()+n);return `${d.getFullYear()}-${String(d.getMonth()+1).padStart(2,'0')}-${String(d.getDate()).padStart(2,'0')}`};
var diff=(date)=>Math.round((new Date(today()+'T00:00:00')-new Date((date||today())+'T00:00:00'))/86400000);
var fmt=(v)=>v?new Date(v+'T00:00:00').toLocaleDateString('tr-TR'):'-';
function apptDate(c){return c.appointmentDate||''}
function isTodayAppointment(c){return c.status==='appointment'&&apptDate(c)===today()}
function bucket(c){if(c.status==='won')return'won'; if(isTodayAppointment(c))return'appointment'; if(c.reminder&&diff(c.reminder)>0)return'overdue'; if(c.reminder===today())return'today'; if(c.status==='appointment')return'appointment'; if(c.status==='new')return'new'; return'all'}
function nextAction(c){if(c.status==='won')return 'Teşekkür mesajı at, müşteri ilişkisini koru.';if(bucket(c)==='overdue')return 'Gecikmiş takip: şimdi WhatsApp veya ara.';if(c.status==='new')return 'İlk temas: WhatsApp ile hızlı dönüş yap.';if(c.status==='contacted')return 'Appointment öner ve uygun saat netleştir.';if(c.status==='appointment')return apptDate(c)===today()?'Bugünkü appointment: müşteri gelmeden önce teyit et.':`Appointment tarihi: ${fmt(apptDate(c))}. Tarihten önce teyit et.`;return 'Takipte: randevu veya ayırma öner.'}
function metrics(){const cs=STATE.customers;return{total:cs.length,new:cs.filter(c=>c.status==='new').length,today:cs.filter(c=>bucket(c)==='today').length,overdue:cs.filter(c=>bucket(c)==='overdue').length,won:cs.filter(c=>c.status==='won').length,contacted:cs.filter(c=>c.status==='contacted').length,followup:cs.filter(c=>c.status==='followup').length,appointment:cs.filter(c=>c.status==='appointment').length,appointmentToday:cs.filter(c=>isTodayAppointment(c)).length,open:cs.filter(c=>c.status!=='won').length}}
function outreachToday(c){return c.outreachDate===today()?Number(c.outreachToday||0):0}
function normalizeAdvisorName(v){return String(v||'').trim()==='Ece'?'Safa':(String(v||'').trim()||'Safa')}
function normalizeText(v){return String(v||'').toLocaleLowerCase('tr').trim()}
/* v2.5 duzeltmesi (bilincli fark): buyuk harf VIP/RING/GIFT de eslesir (ı -> i) */
function tagify(t){t=(t||'').toLocaleLowerCase('tr').replace(/ı/g,'i');let tags=[];if(t.includes('vip'))tags.push('vip');if(t.includes('hediye')||t.includes('gift'))tags.push('hediye');if(t.includes('alyans')||t.includes('wedding'))tags.push('alyans');if(t.includes('ring')||t.includes('yüzük'))tags.push('ring');return tags}
function phoneDigits(p){const d=(p||'').replace(/\D/g,'');return '90'+d.slice(-10)}
