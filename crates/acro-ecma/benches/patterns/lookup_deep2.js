(()=>{ class A{m(){return 1}} class B extends A{n(){return 2}} class C extends B{o(){return 3}} const c=new C; let n=0; for(let i=0;i<300000;i++){ n+=c.m(); } return n; })()
