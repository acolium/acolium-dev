(()=>{
let s=0; for(let i=0;i<1600;i++){const a=new Uint8Array(65536); s+=a[0]+a[65535]; a[65535]=255;} return s;
})()
