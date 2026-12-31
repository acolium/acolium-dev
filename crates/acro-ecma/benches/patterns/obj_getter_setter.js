(()=>{ class T{constructor(){this._v=0} get v(){return this._v} set v(x){this._v=x}} const t=new T; for(let i=0;i<200000;i++) t.v=t.v+1; return t.v; })()
