function run(){const p=new Proxy({a:1},{get(t,k){return t[k];}});let s=0;for(let i=0;i<50000;i++)s+=p.a;return s;}run()
