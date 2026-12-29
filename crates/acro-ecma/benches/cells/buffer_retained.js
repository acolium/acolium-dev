(()=>{
const keep=[]; let s=0; for(let i=0;i<64;i++){const a=new Uint8Array(65536);a[9]=i;keep.push(a);} for(const a of keep)s+=a[9]+a[10]; globalThis.held=keep;return s;
})()
