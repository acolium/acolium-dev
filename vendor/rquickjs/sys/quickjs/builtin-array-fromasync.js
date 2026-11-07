;(function(Array, TypeError, Symbol·asyncIterator, Object·defineProperty, call, Symbol·iterator) {
    "use strict" // result.length=i should throw if .length is not writable
    return async function fromAsync(arrayLike, mapFn=undefined, thisArg=undefined) {
        if (mapFn !== undefined && typeof mapFn !== "function") throw new TypeError("not a function")
        let result, i = 0, isConstructor = typeof this === "function"
        let sync = false, method = arrayLike[Symbol·asyncIterator]
        async function closeOnAbrupt(iter, error) {
            try {
                let returnMethod = iter.return
                if (returnMethod != null) await call(iter, returnMethod)
            } catch (_) {
            }
            throw error
        }
        function closeSyncOnAbrupt(iter, error) {
            try {
                let returnMethod = iter.return
                if (returnMethod != null) call(iter, returnMethod)
            } catch (_) {
            }
            throw error
        }
        if (method == null) sync = true, method = arrayLike[Symbol·iterator]
        if (method == null) {
            let {length} = arrayLike
            length = +length || 0
            result = isConstructor ? new this(length) : Array(length)
            while (i < length) {
                let value = arrayLike[i]
                if (sync) value = await value
                if (mapFn) value = await mapFn.call(thisArg, value, i)
                Object·defineProperty(result, i++, {value, configurable: true, writable: true, enumerable: true})
            }
        } else {
            const iter = call(arrayLike, method)
            result = isConstructor ? new this() : Array()
            for (;;) {
                let {value, done} = await iter.next()
                if (done) break
                if (sync) {
                    try {
                        value = await value
                    } catch (error) {
                        closeSyncOnAbrupt(iter, error)
                    }
                }
                if (mapFn) {
                    try {
                        value = await call(thisArg, mapFn, value, i)
                    } catch (error) {
                        await closeOnAbrupt(iter, error)
                    }
                }
                try {
                    Object·defineProperty(result, i++, {value, configurable: true, writable: true, enumerable: true})
                } catch (error) {
                    await closeOnAbrupt(iter, error)
                }
            }
        }
        result.length = i
        return result
    }
})
