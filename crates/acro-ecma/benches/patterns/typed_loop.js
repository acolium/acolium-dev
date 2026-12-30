(()=>{ const a=new Uint8Array(1000), f=new Float64Array(1000); let n=0; for(let k=0;k<100;k++) for(let i=0;i<1000;i++){a[i]+=i; f[i]+=a[i]*0.5; n+=f[i]} return n|0; })()
