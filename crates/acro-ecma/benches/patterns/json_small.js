(()=>{ const o={id:1,name:'abc',tags:['x','y'],n:{a:null,b:true}}; let n=0; for(let i=0;i<25000;i++) n+=JSON.stringify(JSON.parse(JSON.stringify(o))).length; return n; })()
