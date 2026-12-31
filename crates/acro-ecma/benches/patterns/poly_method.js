(()=>{ class A{f(){return 1}} class B{f(){return 2}} class C{f(){return 3}} class D{f(){return 4}} const o=[new A,new B,new C,new D]; let n=0; for(let i=0;i<300000;i++) n+=o[i&3].f(); return n; })()
