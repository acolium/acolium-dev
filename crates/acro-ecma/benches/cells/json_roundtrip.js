(()=>{
const a=Array.from({length:12000},(_,i)=>({id:i,t:"row"}));const t=JSON.stringify(a);const b=JSON.parse(t);globalThis.held=[a,t,b];return b.length+b[11999].id;
})()
