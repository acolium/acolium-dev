function run(){const w=new WeakMap(),k=[];for(let i=0;i<30000;i++){const o={i};k.push(o);w.set(o,i);}let s=0;for(const o of k)s+=w.get(o);globalThis.held=[w,k];return s;}run()
