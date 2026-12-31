(()=>{
let s=0; for(let i=0;i<1600;i++){const a=new Uint8Array(65536); a.fill(7); s+=a[17]+a[65535];} return s;
})()
