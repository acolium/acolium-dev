(()=>{ class A{} class B extends A{} class C extends B{} const o=[new A,new B,new C,{}]; let n=0; for(let i=0;i<300000;i++) if(o[i&3] instanceof A) n++; return n; })()
